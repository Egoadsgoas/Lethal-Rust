use bytemuck::{Pod, Zeroable};
use glam::Vec3;
use std::collections::{BTreeSet, HashMap};
#[derive(Clone, Copy, Debug, Pod, Zeroable)]
#[repr(C)]
pub struct Vertex {
    pub pos: [f32; 3],
    pub n: [f32; 3],
    pub uv: [f32; 2],
}
#[derive(Debug)]
pub struct Mesh {
    pub v: Vec<Vertex>,
    pub i: Vec<u32>,
    pub bounds: [Vec3; 2],
    pub pos: usize,
    pub normal_count: usize,
    pub tex_count: usize,
    pub zero: usize,
    pub complete_uv: bool,
    pub sections: Vec<(String, std::ops::Range<u32>)>,
    pub groups: BTreeSet<String>,
    pub materials: BTreeSet<String>,
}
fn idx(s: &str, n: usize) -> Result<usize, String> {
    let a = s.parse::<i64>().map_err(|_| format!("bad OBJ index {s}"))?;
    let v = if a < 0 { n as i64 + a } else { a - 1 };
    if v < 0 || v >= n as i64 {
        Err(format!("index {a} not within {n}"))
    } else {
        Ok(v as usize)
    }
}
fn nums<const N: usize>(t: &mut std::str::SplitWhitespace) -> Result<[f32; N], String> {
    let mut a = [0.; N];
    for x in &mut a {
        *x = t
            .next()
            .ok_or("short vector")?
            .parse::<f32>()
            .map_err(|_| "invalid float")?;
        if !x.is_finite() {
            return Err("nonfinite float".into());
        }
    }
    Ok(a)
}
pub fn parse(input: &str) -> Result<Mesh, String> {
    let (mut p, mut n, mut uv) = (
        Vec::<[f32; 3]>::new(),
        Vec::<[f32; 3]>::new(),
        Vec::<[f32; 2]>::new(),
    );
    let (mut v, mut i) = (Vec::<Vertex>::new(), Vec::<u32>::new());
    let mut dedup = HashMap::<(usize, Option<usize>, Option<usize>, usize), u32>::new();
    let mut sections: Vec<(String, std::ops::Range<u32>)> = Vec::new();
    let mut active_group = String::new();
    let mut zero = 0;
    let mut alluv = true;
    let mut groups = BTreeSet::new();
    let mut materials = BTreeSet::new();
    for (lineno, line) in input.lines().enumerate() {
        let mut w = line
            .split('#')
            .next()
            .unwrap_or("")
            .trim_start_matches('\u{feff}')
            .split_whitespace();
        let Some(k) = w.next() else { continue };
        let result = (|| -> Result<(), String> {
            match k {
                "v" => p.push(nums(&mut w)?),
                "vn" => n.push(nums(&mut w)?),
                "vt" => uv.push(nums(&mut w)?),
                "g" | "o" => {
                    active_group = w.collect::<Vec<_>>().join(" ");
                    groups.insert(active_group.clone());
                }
                "usemtl" => {
                    materials.insert(w.collect::<Vec<_>>().join(" "));
                }
                "f" => {
                    let fi = u32::try_from(i.len()).map_err(|_| "too many OBJ indices")?;
                    let end = fi.checked_add(3).ok_or("too many OBJ indices")?;
                    if let Some((g, r)) = sections.last_mut().filter(|(g, _)| g == &active_group) {
                        let _ = g;
                        r.end = end;
                    } else {
                        sections.push((active_group.clone(), fi..end));
                    }
                    let mut f = Vec::new();
                    for term in w {
                        let mut a = term.split('/');
                        let j = idx(a.next().unwrap_or(""), p.len())?;
                        let q = a
                            .next()
                            .filter(|x| !x.is_empty())
                            .map(|x| idx(x, uv.len()))
                            .transpose()?;
                        let h = a
                            .next()
                            .filter(|x| !x.is_empty())
                            .map(|x| idx(x, n.len()))
                            .transpose()?;
                        if a.next().is_some() {
                            return Err("bad corner".into());
                        }
                        f.push((j, q, h));
                    }
                    if f.len() != 3 {
                        return Err(format!(
                            "expected exported triangles, got {} vertices",
                            f.len()
                        ));
                    }
                    let aa = Vec3::from_array(p[f[0].0]);
                    let bb = Vec3::from_array(p[f[1].0]);
                    let cc = Vec3::from_array(p[f[2].0]);
                    let face = (bb - aa).cross(cc - aa).normalize_or_zero();
                    if face == Vec3::ZERO {
                        zero += 1;
                    }
                    for (j, q, h) in f {
                        let key = (j, q, h, if h.is_none() { lineno } else { 0 });
                        alluv &= q.is_some();
                        let index = *dedup.entry(key).or_insert_with(|| {
                            let k = v.len() as u32;
                            v.push(Vertex {
                                pos: p[j],
                                n: h.map(|h| n[h]).unwrap_or_else(|| face.to_array()),
                                uv: q.map(|q| uv[q]).unwrap_or([0.; 2]),
                            });
                            k
                        });
                        i.push(index);
                    }
                }
                _ => {}
            };
            Ok(())
        })();
        result.map_err(|e| format!("line {}: {e}", lineno + 1))?;
    }
    if i.is_empty() || i.len() / 3 == zero {
        return Err("no nondegenerate triangles".into());
    }
    let mut lo = Vec3::splat(f32::INFINITY);
    let mut hi = -lo;
    for x in &v {
        let a = Vec3::from_array(x.pos);
        lo = lo.min(a);
        hi = hi.max(a);
    }
    Ok(Mesh {
        v,
        i,
        bounds: [lo, hi],
        pos: p.len(),
        normal_count: n.len(),
        tex_count: uv.len(),
        zero,
        complete_uv: alluv,
        sections,
        groups,
        materials,
    })
}
#[cfg(test)]
mod tests {
    use super::*;
    const T: &str = "v 0 0 0\nv 1 0 0\nv 0 1 0\n";
    #[test]
    fn indexed() {
        let m = parse(&format!("{T}f -3 -2 -1")).unwrap();
        assert_eq!(m.pos, 3);
        assert_eq!(m.i.len(), 3);
        assert_eq!(m.v[0].n, [0., 0., 1.]);
        assert!(!m.complete_uv);
    }
    #[test]
    fn groups_and_uv() {
        let m = parse(&format!(
            "{T}vt 0 1\nvt 0 0\nvt 1 0\nvn 0 0 1\ng part\nusemtl metal\nf 1/1/1 2/2/1 3/3/1"
        ))
        .unwrap();
        assert!(m.complete_uv && m.materials.contains("metal") && m.groups.contains("part"));
        assert_eq!(m.v[0].uv, [0., 1.]);
    }
    #[test]
    fn invalid() {
        for bad in [
            "f 1 2 0",
            "f 1 2 4",
            "f 1/1 2 3",
            "f 1 1 1",
            "f 1 2 3 1",
            "v NaN 0 0",
        ] {
            assert!(parse(&format!("{T}{bad}")).is_err());
        }
    }
}
