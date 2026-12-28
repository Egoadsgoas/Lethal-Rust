use lre_original_arms_ik::{
    math::from_to, solve_fabrik, Binding, ChainStream, Parameters, Pose, Q, V,
};
use serde::Deserialize;
use std::fs;
#[derive(Deserialize)]
struct Bind {
    positions: Vec<V>,
    tip_rotation: Q,
    target: Pose,
    keep_position: bool,
    keep_rotation: bool,
}
#[derive(Deserialize)]
#[serde(tag = "kind", rename_all = "snake_case")]
enum C {
    Fabrik {
        points: Vec<V>,
        lengths: Vec<f32>,
        target: V,
        tolerance: f32,
        reach: f32,
        max_iterations: i32,
    },
    FromTo {
        from: V,
        to: V,
    },
    Job {
        stream: ChainStream,
        bind: Bind,
        target: Pose,
        parameters: Parameters,
    },
}
fn main() -> Result<(), Box<dyn std::error::Error>> {
    let file = std::env::args()
        .nth(1)
        .ok_or("pass owner-local ChainIK cases")?;
    let v: Vec<C> = serde_json::from_slice(&fs::read(file)?)?;
    let output=v.into_iter().map(|x|->Result<_,String>{
  Ok(match x {
   C::Fabrik{mut points,lengths,target,tolerance,reach,max_iterations}=>{
    let r=solve_fabrik(&mut points,&lengths,target,tolerance,reach,max_iterations)?;
    serde_json::json!({"rotated":r.rotated,"positions":points})},
   C::FromTo{from,to}=>serde_json::json!(from_to(from,to)),
   C::Job{mut stream,bind,target,parameters}=>{
    let binding=Binding::bind(&bind.positions,bind.tip_rotation,bind.target,bind.keep_position,bind.keep_rotation)?;
    let pose=stream.apply(&binding,target,parameters)?;
    serde_json::json!({"binding":binding,"desired":pose.desired,"positions":pose.positions,"rotations":pose.rotations,"world":pose.world})
   },
  })
 }).collect::<Result<Vec<_>,_>>()?;
    println!("{}", serde_json::to_string(&output)?);
    Ok(())
}
