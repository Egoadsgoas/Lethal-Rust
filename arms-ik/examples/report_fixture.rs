use lre_original_arms_ik::{
    fixtures,
    math::{mag, sub},
};
use std::path::Path;
fn main() -> Result<(), Box<dyn std::error::Error>> {
    let dir = std::env::args()
        .nth(1)
        .ok_or("pass local original-port/assets folder")?;
    let cases = fixtures::load(Path::new(&dir))?;
    let outputs=cases.iter().map(|x|->Result<_,String>{
  let result=x.evaluate()?;
  let tip=result.positions.last().unwrap();
  Ok(serde_json::json!({"constraint":x.constraint,"target_source":x.target_id,"source_sample":x.sample,"params":x.parameters,
  "logical_world_bind_lengths":x.binding.lengths,"input_matrix_max_delta":x.pre_ik_error(),
  "tip_target_error_m":mag(sub(*tip,x.target.position)),"fabrik":result.solver}))
 }).collect::<Result<Vec<_>,_>>()?;
    println!("{}", serde_json::to_string_pretty(&outputs)?);
    Ok(())
}
