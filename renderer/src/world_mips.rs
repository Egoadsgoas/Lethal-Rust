//! Linear-light minification for opaque, sRGB world albedos. UI, visor, CRT and
//! source textures with nontrivial alpha have their original sampling behavior.
use std::sync::OnceLock;

pub(super) fn mip_count(w: u32, h: u32, rgba: &[u8]) -> u32 {
    debug_assert!(w > 0 && h > 0);
    debug_assert_eq!(rgba.len(), w as usize * h as usize * 4);
    // Alpha-test coverage settings of the exporter are not yet carried through.
    // Do not thin gratings or lose leaves by averaging their alpha channel.
    if rgba.chunks_exact(4).all(|p| p[3] == 255) { w.max(h).ilog2()+1 } else { 1 }
}

struct Tables { linear: [u32; 256], srgb: Box<[u8]> }
fn tables() -> &'static Tables {
    static LUT: OnceLock<Tables> = OnceLock::new();
    LUT.get_or_init(|| {
        let linear = std::array::from_fn(|i| {
            let v=i as f64/255.;
            let l=if v <= 0.04045 {v/12.92} else {((v+0.055)/1.055).powf(2.4)};
            (l*65535.).round() as u32
        });
        // Heap allocation is intentional; this also avoids a large stack array
        // on worker threads. Built once per process, not per image or mip level.
        let srgb=(0..=65535).map(|i| {
            let l=i as f64/65535.;
            let s=if l<=0.0031308 {12.92*l} else {1.055*l.powf(1./2.4)-0.055};
            (s*255.).round() as u8
        }).collect::<Vec<_>>().into_boxed_slice();
        Tables{linear,srgb}
    })
}

/// Average the exact coverage of each source texel in the destination footprint.
/// For odd sizes (e.g. 5 -> 2) the boundary pixel is apportioned between bins.
/// No edge clamp/crop and no filtering of display-referred sRGB bytes.
pub(super) fn next(w: u32, h: u32, src: &[u8]) -> (u32,u32,Vec<u8>) {
    let (nw,nh)=((w/2).max(1),(h/2).max(1));
    let mut out=Vec::with_capacity(nw as usize*nh as usize*4);
    let t=tables();
    let (w,h,nw64,nh64)=(w as u64,h as u64,nw as u64,nh as u64);
    let area=w*h;
    for y in 0..nh64 {
        let (top,bottom)=(y*h,(y+1)*h);
        for x in 0..nw64 {
            let (left,right)=(x*w,(x+1)*w);
            let mut sum=[0u64;3];
            for sy in top/nh64..bottom.div_ceil(nh64) {
                let wy=bottom.min((sy+1)*nh64)-top.max(sy*nh64);
                for sx in left/nw64..right.div_ceil(nw64) {
                    let a=wy*(right.min((sx+1)*nw64)-left.max(sx*nw64));
                    let i=((sy*w+sx)*4) as usize;
                    for c in 0..3 { sum[c]+=u64::from(t.linear[usize::from(src[i+c])])*a; }
                }
            }
            for s in sum { out.push(t.srgb[((s+area/2)/area) as usize]); }
            out.push(255);
        }
    }
    (nw,nh,out)
}

#[cfg(test)]
mod tests {
    use super::*;
    fn gray(xs:&[u8])->Vec<u8>{xs.iter().flat_map(|&v|[v,v,v,255]).collect()}
    #[test] fn linear_light_checker_preserves_base() {
        let src=gray(&[0,255,255,0]); let before=src.clone();
        assert_eq!(mip_count(2,2,&src),2);
        assert_eq!(next(2,2,&src),(1,1,gray(&[188]))); assert_eq!(src,before);
    }
    #[test] fn odd_edges_and_1d_axes() {
        assert_eq!(next(5,1,&gray(&[0,0,255,0,0])),(2,1,gray(&[124,124])));
        assert_eq!(next(1,3,&gray(&[0,0,255])),(1,1,gray(&[156])));
        let mut src=gray(&[77; 33]); for (w,h) in [(11,3),(5,1),(2,1)] {
            let (_,_,dst)=next(w,h,&src); assert!(dst.chunks_exact(4).all(|p|p==[77,77,77,255])); src=dst;
        }
    }
    #[test] fn cutouts_and_fallback_keep_original() {
        let mut src=gray(&[255;8]); assert_eq!(mip_count(4,2,&src),3);
        src[3]=0; assert_eq!(mip_count(4,2,&src),1); assert_eq!(mip_count(1,1,&[255;4]),1);
    }
}