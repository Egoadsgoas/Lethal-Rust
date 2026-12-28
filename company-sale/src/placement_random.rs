//! Recreation of the installed engine's public gameplay Random.Range(float,float) semantics.
//! Uses a fresh local session stream, not the original game's previous global draw history.
//! A source counter samples X, Y and Z even though it discards the middle value.
#[derive(Clone,Copy,Debug)]
pub struct PlacementRandom([u32;4]);
impl PlacementRandom{
    pub fn init(seed:i32)->Self{let a=seed as u32;let next=|n:u32|n.wrapping_mul(1_812_433_253).wrapping_add(1);
        let b=next(a);let c=next(b);Self([a,b,c,next(c)])}
    pub fn with_state(state:[u32;4])->Self{Self(state)}
    pub fn state(&self)->[u32;4]{self.0}
    pub fn range(&mut self,min:f32,max:f32)->f32{
        let[a,b,c,d]=self.0;let t=a^(a<<11);let s=d^t^((t^(d>>11))>>8);self.0=[b,c,d,s];
        let weight=(s&0x7fffff) as f32*f32::from_bits(0x34000001);
        // Exact scalar float operation order; do not use mul_add or min + (max-min)*t.
        let low=min*weight;let high=max*(1.-weight);high+low
    }
    pub fn bounds_sample(&mut self,min:[f32;3],max:[f32;3])->Result<[f32;3],&'static str>{
        if (0..3).any(|i|!min[i].is_finite()||!max[i].is_finite()||min[i]>max[i]){return Err("invalid physical counter bounds")}
        Ok(std::array::from_fn(|i|self.range(min[i],max[i])))
    }
}
#[cfg(test)]mod tests{use super::*;
#[test]#[ignore="requires explicit private test fixture directory"]fn matches_native_registered_range_routine_vectors(){
 let root=std::env::var_os("LRE_QA_FIXTURE_ROOT").map(std::path::PathBuf::from).expect("explicit local fixture root required");
 let path=root.join("company-sale/oracle/gameplay-range-vectors.json");
 let cases:serde_json::Value=serde_json::from_slice(&std::fs::read(path).expect("local test fixture unavailable")).unwrap();
 for set in cases["cases"].as_array().unwrap(){let mut rng=PlacementRandom::init(set["seed"].as_i64().unwrap() as i32);
 assert_eq!(serde_json::json!(rng.state()),set["init"]);for v in set["draws"].as_array().unwrap(){
 let f=|i:usize|f32::from_bits(v[i].as_u64().unwrap() as u32);
 assert_eq!(rng.range(f(0),f(1)).to_bits(),v[2].as_u64().unwrap()as u32);}
 assert_eq!(serde_json::json!(rng.state()),set["end"]);}}
}