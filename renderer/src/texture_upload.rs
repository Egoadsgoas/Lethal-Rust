//! Per-additive-scene upload accounting. Only the dedicated arrival worker should
//! use a finite budget; ordinary frame/held-item paths must not poll/wait here.
//! Metrics count exact texture block payload and a conservative padded-row staging
//! bound for these writes, not actual driver heap residency or other thread writes.
use super::world_mips;
use serde_json::{Value,json};
use std::time::Instant;
use wgpu as g;
type R<T>=Result<T,String>;
pub(super) const ARRIVAL_BUDGET_BYTES:u64=64*1024*1024;

#[derive(Default)]
pub(super) struct Batch{
    limit:Option<u64>,pending:u64,peak_pending:u64,payload:u64,padded:u64,
    textures:u64,mips:u64,writes:u64,flushes:u64,wait_ms:f64,
    rgba_mip_payload:u64,aux_payload:u64
}
fn arithmetic()->String{"texture upload accounting overflow".into()}
fn padded_row(row:u64)->R<u64>{
    let a=u64::from(g::COPY_BYTES_PER_ROW_ALIGNMENT);
    row.checked_add(a-1).map(|x|x/a*a).ok_or_else(arithmetic)
}
fn bytes(row:u64,height:u32)->R<(u64,u64)>{
    Ok((row.checked_mul(u64::from(height)).ok_or_else(arithmetic)?,
        padded_row(row)?.checked_mul(u64::from(height)).ok_or_else(arithmetic)?))
}
impl Batch{
    pub(super) fn new(limit:Option<u64>)->R<Self>{
        if limit.is_some_and(|l|l<u64::from(g::COPY_BYTES_PER_ROW_ALIGNMENT)){return Err("texture upload limit smaller than a row".into())}
        Ok(Self{limit,..Self::default()})
    }
    fn note(&mut self,payload:u64,padded:u64,writes:u64)->R<()>{
        self.pending=self.pending.checked_add(padded).ok_or_else(arithmetic)?;
        if self.limit.is_some_and(|l|self.pending>l){return Err("texture upload staging budget exceeded".into())}
        self.peak_pending=self.peak_pending.max(self.pending);
        self.payload=self.payload.checked_add(payload).ok_or_else(arithmetic)?;
        self.padded=self.padded.checked_add(padded).ok_or_else(arithmetic)?;
        self.writes=self.writes.checked_add(writes).ok_or_else(arithmetic)?;
        Ok(())
    }
    pub(super) fn flush(&mut self,d:&g::Device,q:&g::Queue)->R<()>{
        // Unbounded callers never submit or wait unexpectedly.
        if self.limit.is_none()||self.pending==0{return Ok(())}
        let at=Instant::now();
        let index=q.submit(std::iter::empty::<g::CommandBuffer>());
        // Wait only for the specific submitted copy work. This is on lre-arrival,
        // not the renderer update/draw function, and excludes later frame submissions.
        d.poll(g::PollType::WaitForSubmissionIndex(index)).map_err(|e|e.to_string())?;
        self.wait_ms+=at.elapsed().as_secs_f64()*1000.;
        self.pending=0;self.flushes+=1;Ok(())
    }
    pub(super) fn before_aux(&mut self,d:&g::Device,q:&g::Queue,padded:u64)->R<()>{
        // Existing auxiliary image loaders write a known small whole image/cube.
        // Isolate them as one bounded worker batch without altering source bytes.
        if self.limit.is_some_and(|l|padded>l){return Err("auxiliary upload exceeds budget".into())}
        self.flush(d,q)
    }
    pub(super) fn note_aux(&mut self,payload:u64,padded:u64,writes:u64)->R<()>{
        self.note(payload,padded,writes)?;
        self.aux_payload=self.aux_payload.checked_add(payload).ok_or_else(arithmetic)?;
        Ok(())
    }
    fn write_rgba(&mut self,d:&g::Device,q:&g::Queue,t:&g::Texture,level:u32,width:u32,height:u32,data:&[u8])->R<()>{
        if width==0||height==0{return Err("zero-sized mip".into())}
        let row=u64::from(width)*4;let pitch=padded_row(row)?;let (all,_)=bytes(row,height)?;
        if u64::try_from(data.len()).ok()!=Some(all){return Err("RGBA mip bytes differ from dimensions".into())}
        if self.limit.is_some_and(|l|pitch>l){return Err("one texture row exceeds upload budget".into())}
        let mut y=0u32;
        while y<height{
            if let Some(l)=self.limit{if self.pending.checked_add(pitch).ok_or_else(arithmetic)?>l{self.flush(d,q)?;}}
            let rows=if let Some(l)=self.limit{u32::try_from(((l-self.pending)/pitch).min(u64::from(height-y))).map_err(|_|arithmetic())?}else{height-y};
            if rows==0{return Err("failed to reserve a texture upload band".into())}
            let (payload,padded)=bytes(row,rows)?;
            let start=usize::try_from(row*u64::from(y)).map_err(|_|arithmetic())?;
            let end=start.checked_add(usize::try_from(payload).map_err(|_|arithmetic())?).ok_or_else(arithmetic)?;
            let mut dest=t.as_image_copy();dest.mip_level=level;dest.origin.y=y;
            self.note(payload,padded,1)?;
            q.write_texture(dest,&data[start..end],g::TexelCopyBufferLayout{offset:0,
                bytes_per_row:Some(u32::try_from(row).map_err(|_|arithmetic())?),rows_per_image:Some(rows)},
                g::Extent3d{width,height:rows,depth_or_array_layers:1});
            y=y.checked_add(rows).ok_or_else(arithmetic)?;
        }
        self.rgba_mip_payload=self.rgba_mip_payload.checked_add(all).ok_or_else(arithmetic)?;
        self.mips+=1;Ok(())
    }
    pub(super) fn put_rgba(&mut self,d:&g::Device,q:&g::Queue,w:u32,h:u32,rgba:&[u8],readback:bool)->R<g::Texture>{
        if w==0||h==0||u64::try_from(rgba.len()).ok()!=Some(u64::from(w)*u64::from(h)*4){return Err("wrong RGBA input dimensions".into())}
        let levels=world_mips::mip_count(w,h,rgba);
        let usage=g::TextureUsages::TEXTURE_BINDING|g::TextureUsages::COPY_DST|
            if readback{g::TextureUsages::COPY_SRC}else{g::TextureUsages::empty()};
        let t=d.create_texture(&g::TextureDescriptor{
            label:Some("original world albedo and linear-light minification chain"),
            size:g::Extent3d{width:w,height:h,depth_or_array_layers:1},
            mip_level_count:levels,sample_count:1,dimension:g::TextureDimension::D2,
            format:g::TextureFormat::Rgba8UnormSrgb,usage,view_formats:&[]
        });
        self.write_rgba(d,q,&t,0,w,h,rgba)?;
        let (mut width,mut height,mut temp)=(w,h,Vec::new());
        for level in 1..levels{
            let src=if level==1{rgba}else{&temp};
            (width,height,temp)=world_mips::next(width,height,src);
            self.write_rgba(d,q,&t,level,width,height,&temp)?;
        }
        self.textures+=1;Ok(t)
    }
    pub(super) fn report(&self)->Value{json!({
        "worker_budget_bytes":self.limit,"tracked_padded_pending_peak_bytes":self.peak_pending,
        "tracked_padded_pending_at_return_bytes":self.pending,"texture_payload_bytes":self.payload,
        "rgba8_world_mip_payload_bytes":self.rgba_mip_payload,"aux_texture_payload_bytes":self.aux_payload,
        "conservative_aligned_copy_bytes":self.padded,"world_textures":self.textures,"world_mips":self.mips,
        "texture_writes":self.writes,"worker_copy_submissions":self.flushes,"worker_submit_and_wait_ms":self.wait_ms,
        "scope":"Only this loader's tracked texture writes, exact block payload + conservative 256-aligned staging rows; not driver heap, frame writes, mesh/uniform data or other arrivals."
    })}
}
/// Existing March bathymetry texture, precisely 513x513 RGBA8.
pub(super) fn rgba_aux(w:u32,h:u32)->R<(u64,u64,u64)>{let (n,p)=bytes(u64::from(w)*4,h)?;Ok((n,p,1))}
/// Existing verified :1839 HDR sky payload, six faces, mip block sizes from source_sky.
pub(super) fn source_sky_bc6h()->R<(u64,u64,u64)>{
    let(mut n,mut p)=(0,0);for mip in 0..11{
        let side=(1024u32>>mip).max(4)/4;let (a,b)=bytes(u64::from(side)*16,side)?;
        n+=6*a;p+=6*b;
    }Ok((n,p,66))
}
#[cfg(test)]mod tests{
    use super::*;
    #[test]fn padded_rows_and_authored_resources(){
        assert_eq!(bytes(513*4,513).unwrap(),(1052676,1181952));
        assert_eq!(source_sky_bc6h().unwrap().0,8_388_768);
        assert!(source_sky_bc6h().unwrap().1<ARRIVAL_BUDGET_BYTES);
        assert!(Batch::new(Some(255)).is_err());
    }
}
