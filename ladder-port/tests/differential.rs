use lre_original_ladder_port::*;
use std::io::{BufRead, BufReader};
use std::path::Path;
fn f(x: &str) -> f32 {
    x.parse().unwrap()
}
fn v(x: &str) -> Vec3 {
    let mut parse = x.split(',').map(f);
    std::array::from_fn(|_| parse.next().unwrap())
}
fn eq(x: Vec3, y: Vec3, line: &str) {
    assert_eq!(x.map(f32::to_bits), y.map(f32::to_bits), "{line}");
}
#[test]
#[ignore = "requires locally generated pinned reference data"]
fn compare_independent_ladder_reference() {
    let out = std::env::var("LRE_LADDER_VECTOR_FILE").unwrap();
    let data = Catalogue::load(
        Path::new(env!("CARGO_MANIFEST_DIR"))
            .join("../assets/original-experimentation-traversal.json"),
    )
    .unwrap();
    let mut a = 0;
    let mut b = 0;
    for line in BufReader::new(std::fs::File::open(out).unwrap()).lines() {
        let line = line.unwrap();
        let p: Vec<_> = line.split('|').collect();
        match p[0] {
            "#" => assert_eq!(
                p[1],
                "774EFCF54CF475373938643AC32D5529755F12C86F3FA29735E2F7D00C2309F7"
            ),
            "entry" => {
                let l = data.ladder(p[1]).unwrap();
                let body = f(p[2]);
                let root = f(p[3]);
                let low = l.bottom.position[1];
                let high = l.top.position[1];
                let target = entry_target(l.horizontal.position, body, low, high);
                let probe = entry_probe(v(p[4]), target, root, high);
                eq(target, v(p[5]), &line);
                eq(probe.to, v(p[6]), &line);
                let e = match p[7] {
                    "1" => Some(Endpoint::Bottom),
                    "2" => Some(Endpoint::Top),
                    _ => None,
                };
                assert_eq!(reached_endpoint(body, low, high), e, "{line}");
                a += 1;
            }
            "motion" => {
                let from = v(p[1]);
                let to = v(p[2]);
                let up = v(p[3]);
                let fraction = snap_fraction(f(p[4]), f(p[5]));
                assert_eq!(fraction.to_bits(), f(p[6]).to_bits(), "{line}");
                eq(snap_position(from, to, fraction), v(p[7]), &line);
                let y = f(p[8]);
                eq(climb_position(from, up, y, 3.0, f(p[9])), v(p[10]), &line);
                let ray = climb_probe(v(p[11]), from, up, y);
                eq(ray.from, v(p[12]), &line);
                eq(ray.to, v(p[13]), &line);
                b += 1;
            }
            _ => panic!("unsupported verification case"),
        }
    }
    assert_eq!((a, b), (7168, 4096));
    println!("Passed {} exact differential inputs: {} placed original ladders and {} numeric climb/snap/probe cases.",a+b,a,b);
}
