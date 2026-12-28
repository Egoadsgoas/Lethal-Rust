#![cfg(feature="entry-oracle")]
use lre_original_dungeon::{entry::Factory,Experimentation};
use serde_json::Value;
use std::path::Path;
#[test]
fn verify_whole_branch_pass_and_refuse_uncertified_layouts(){
    let root=Path::new(env!("CARGO_MANIFEST_DIR"));
    let asset=root.join("../assets/original-factory-dungen.json");
    let f=Factory::load(&asset).unwrap();
    let exp=Experimentation::load(&asset,&root.join("../assets/original-spawn-serialized.json")).unwrap();
    let capture=std::fs::read_to_string(root.join("private/oracle/branch-pass.jsonl")).expect("run verify-branch-pass.ps1 first");
    let mut matched=(0,0,0,0);let mut divergence=Vec::new();let mut seeds=std::collections::BTreeSet::new();
    for line in capture.lines(){
        let s:Value=serde_json::from_str(line).unwrap();
        let seed=i32::try_from(s["mapSeed"].as_i64().unwrap()).unwrap();
        assert!(seeds.insert(seed));
        let p=f.first_main_path(&exp.first_floor(seed,true)).unwrap();
        let x=f.replay_branch_pass(&p).unwrap();
        match x.check_managed_capture(&s){
            Ok(rooms)=>{
                let accepted=x.requests.iter().filter(|v|v.accepted.is_some()).count();
                assert_eq!(rooms.iter().count(),x.main_count+accepted);
                let a:usize=x.requests.iter().map(|r|r.attempts).sum();
                println!("seed {seed}: {} main + {accepted} branch proxies; {} original requests; {a} candidate collision checks",x.main_count,x.requests.len());
                matched.0+=1;matched.1+=accepted;matched.2+=x.requests.len();matched.3+=a;
                let mut bad=s.clone();bad["nextDrawBits"]=0.into();assert_eq!(x.check_managed_capture(&bad).unwrap_err().field,"nextDrawBits");
                let mut bad=s.clone();bad["requests"][1]["parent"]=(-1).into();
                assert_eq!(x.check_managed_capture(&bad).unwrap_err().request,Some(1));
            },
            Err(d)=>{
                println!("NOT verified seed {seed}: first discrepancy {:?}, {}",d.request,d.field);
                // Track known mismatches, never count them as matched. A genuine fix is allowed.
                let known=match seed{42=>Some((43,"attempts")),60=>Some((76,"positionLocalToRoot")),83=>Some((99,"positionLocalToRoot")),189=>Some((76,"attempts")),_=>None};
                assert_eq!(known,d.request.map(|n|(n,d.field.as_str())),"unexpected regression seed {seed}");
                divergence.push(seed);
            }
        }
    }
    assert_eq!(seeds,std::collections::BTreeSet::from([-4082,-3977,3,28,42,60,83,103,107,122,129,139,147,153,189]));
    println!("fully matched seeds/branch placements/requests/collision checks: {matched:?}; blocked {divergence:?}");
    assert!(matched.0>=11 && matched.1>=468 && matched.2>=896 && matched.3>=16173);
    if std::env::var_os("LRE_REQUIRE_ALL_BRANCH_MATCHES").is_some(){assert!(divergence.is_empty(),"not all branch layouts match")}
}
