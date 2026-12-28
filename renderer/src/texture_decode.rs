//! Bounded, single-payload PNG decode for the native texture upload path.
//! Preserve the existing normalized RGBA8 pixels; no image scaling or quality change.
use std::{fs::File,io::BufReader,path::Path};

const MAX_DIMENSION:u32=8192;
const MAX_RGBA_BYTES:usize=256*1024*1024;
const DECODER_INTERNAL_BYTES:usize=64*1024*1024;

fn checked_rgba_len(w:u32,h:u32)->Result<usize,String>{
    if w==0||h==0||w>MAX_DIMENSION||h>MAX_DIMENSION{return Err(format!("PNG dimensions out of budget: {w}x{h} (maximum {MAX_DIMENSION})"))}
    let n=(w as usize).checked_mul(h as usize).and_then(|v|v.checked_mul(4)).ok_or("PNG byte count overflow")?;
    if n>MAX_RGBA_BYTES||n>isize::MAX as usize{return Err("PNG decoded RGBA8 exceeds byte budget".into())}
    Ok(n)
}

pub(super) fn load_png(path:&Path)->Result<(u32,u32,Vec<u8>),String>{
    let err=|e:&dyn std::fmt::Display|format!("{}: {e}",path.display());
    let file=File::open(path).map_err(|e|err(&e))?;
    let mut decoder=png::Decoder::new(BufReader::new(file));
    // The header check happens before read_info, metadata/row decoder setup, or pixel allocation.
    decoder.set_limits(png::Limits{bytes:DECODER_INTERNAL_BYTES});
    decoder.set_transformations(png::Transformations::EXPAND|png::Transformations::STRIP_16);
    let (header_width,header_height)=decoder.read_header_info().map_err(|e|err(&e))?.size();
    let capacity=checked_rgba_len(header_width,header_height)?;
    let mut reader=decoder.read_info().map_err(|e|err(&e))?;
    let (color,depth)=reader.output_color_type();
    if depth!=png::BitDepth::Eight||!matches!(color,png::ColorType::Rgba|png::ColorType::Rgb|png::ColorType::Grayscale|png::ColorType::GrayscaleAlpha){
        return Err("unsupported normalized PNG pixel format".into())
    }
    let n=reader.output_buffer_size().ok_or("PNG output size out of budget")?;
    if n==0||n>capacity||n>MAX_RGBA_BYTES{return Err("PNG normalized output exceeds budgeted RGBA capacity".into())}
    // The one user payload allocation is final RGBA capacity. png writes exact normalized
    // source channels into its prefix, and already-RGBA images need no subsequent copy.
    let mut bytes=Vec::new();
    bytes.try_reserve_exact(capacity).map_err(|e|err(&e))?;
    bytes.resize(capacity,0);
    let info=reader.next_frame(&mut bytes[..n]).map_err(|e|err(&e))?;
    // Retain the existing first-frame behavior (including smaller APNG frame rects).
    if info.width>header_width||info.height>header_height||info.color_type!=color||info.bit_depth!=depth{
        return Err("PNG frame violates checked header dimensions or normalized format".into())
    }
    let out=checked_rgba_len(info.width,info.height)?;
    let samples=color.samples();
    let pixels=out/4;
    let src_len=pixels.checked_mul(samples).ok_or("PNG frame channel overflow")?;
    if src_len!=info.buffer_size()||src_len>n||out>capacity{return Err("PNG decoded frame byte count mismatch".into())}
    if color!=png::ColorType::Rgba {
        // Walk backwards, so all unread compact source pixels precede each RGBA destination.
        // No temporary second image, including grayscale, palette expansion and RGB+tRNS.
        for i in (0..pixels).rev(){
            let j=i*samples;
            let rgba=match color{
                png::ColorType::Rgb=>[bytes[j],bytes[j+1],bytes[j+2],255],
                png::ColorType::Grayscale=>[bytes[j],bytes[j],bytes[j],255],
                png::ColorType::GrayscaleAlpha=>[bytes[j],bytes[j],bytes[j],bytes[j+1]],
                _=>return Err("unsupported normalized PNG color".into()),
            };
            bytes[i*4..i*4+4].copy_from_slice(&rgba);
        }
    }
    bytes.truncate(out);
    Ok((info.width,info.height,bytes))
}

#[cfg(test)]
mod tests{
    use super::*;
    #[test]
    fn header_budget_exact_bound_and_reject(){
        assert_eq!(checked_rgba_len(1,1).unwrap(),4);
        assert_eq!(checked_rgba_len(8192,8192).unwrap(),MAX_RGBA_BYTES);
        for (w,h) in [(0,1),(1,0),(8193,1),(1,8193),(u32::MAX,u32::MAX)]{
            assert!(checked_rgba_len(w,h).is_err());
        }
    }
}
