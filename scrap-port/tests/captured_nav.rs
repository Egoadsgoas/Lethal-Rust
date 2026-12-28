//! Contract tests with explicitly synthetic callback results: NEVER an original interior trace.
use lre_original_scrap_port::{run,Context,NativeNavResult,Source,captured_nav::{run_captured,Answer,Observation}};
use lre_original_spawn::{SeededRandom,SpawnRandom};
use std::{cell::RefCell,path::Path};

#[test]
fn capture_is_ordered_complete_and_transactional(){
    let source=Source::load(&Path::new(env!("CARGO_MANIFEST_DIR")).join("original-scrap-sources.json")).unwrap();
    let level=source.levels.iter().find(|l|l.id=="sharedassets3.assets:34528").unwrap();
    let ctx=Context{dungeon_type:0,challenge:false,increased_scrap_spawn_rate_index:None,bound_amount_multiplier:1.,bound_value_multiplier:1.};
    let markers=&source.experiment_prefix.enabled_authored_markers_in_fixture_order;
    let mut checked=false;
    for seed in 1..=96 {
        let mut baseline=SeededRandom::new(seed);
        let rows=RefCell::new(Vec::<Observation>::new());
        let expected=run(&mut baseline,level,&source.items,ctx,markers,|m,q|{
            let mut buf=rows.borrow_mut();let hit=buf.len()%2==0;
            buf.push(Observation{marker:m.id.clone(),center:q.center_before_random,query:q.query_position,max_distance:q.max_distance,area_mask:q.area_mask,
                result:if hit{Answer::Hit(q.query_position)}else{Answer::Miss}});
            if hit {NativeNavResult::ObservedHit(q.query_position)}else{NativeNavResult::ObservedMiss}
        }).unwrap();
        let rows=rows.into_inner();if rows.len()<2{continue}
        let serialized=serde_json::to_vec(&rows).unwrap();
        let records:Vec<Observation>=serde_json::from_slice(&serialized).unwrap();
        let mut same=SeededRandom::new(seed);
        let actual=run_captured(&mut same,level,&source.items,ctx,markers,&records).unwrap();
        assert_eq!(serde_json::to_value(expected).unwrap(),serde_json::to_value(actual).unwrap());
        assert_eq!(baseline.next_double().to_bits(),same.next_double().to_bits());
        for n in 0..9 {
            let mut wrong=records.clone();
            match n{
              0=>{wrong.pop();},1=>{wrong.push(wrong[0].clone());},2=>{wrong.swap(0,1);},
              3=>wrong[0].area_mask^=1,4=>wrong[0].query[0]+=1.,5=>wrong[0].max_distance+=1.,
              6=>wrong[0].marker.push('!'),7=>wrong[0].result=Answer::Hit([f32::NAN,0.,0.]),
              _=>wrong[0].result=Answer::Hit([1e9,1e9,1e9])
            }
            let mut start=SeededRandom::new(seed);
            assert!(run_captured(&mut start,level,&source.items,ctx,markers,&wrong).is_err(),"case {n}");
            assert_eq!(start.next_double().to_bits(),SeededRandom::new(seed).next_double().to_bits(),"rollback case {n}");
        }
        checked=true;break;
    }
    assert!(checked,"test requires at least two observed callback requests");
}
