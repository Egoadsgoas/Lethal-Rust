//! Source-authored :6891 special interaction lock. No raw-key or guessed anchor.
use super::*;
#[derive(Clone, Copy)]
pub(crate) struct LeverPose { root:Vec3, yaw:f32 }
impl LeverPose {
    #[cfg(test)] pub(crate) fn anchor(self)->Vec3 { self.root }
    pub fn load(assets:&Path)->F<Option<Self>> {
        let p=assets.join("original-lever-player-lock.json");
        if !p.try_exists()?{return Ok(None)}
        let f=source::json_file(&p)?;
        check(f["schema"]==1 && f["trigger"]=="level3:6891" && f["position_node"]=="level3:2327"
            && f["lock_player_position"]==true && f["hide_player_item"]==false && f["clamp_looking"]==false
            && f["animation"]=="SA_PullLever" && (f["wait_s"].as_f64().unwrap_or_default()-1.67).abs()<1e-5,
            "unexpected lever lock binding")?;
        let graph=source::json_file(&assets.join("scene-graphs/level3.json"))?;
        let nodes=graph["transforms"].as_array().ok_or("no source transforms")?;
        let mut id="level3:2327";
        let mut chain=Vec::new();
        for _ in 0..16 {
            let n=nodes.iter().find(|v|v["id"]==id).ok_or("missing lever lock transform")?;
            chain.push(json!({"localPosition":n["m_LocalPosition"],"localRotation":n["m_LocalRotation"],"localScale":n["m_LocalScale"]}));
            match n["m_Father"]["ref"].as_str() {
                Some(next)=>{id=next;},
                None=>{chain.reverse();let (root,forward)=source::transform(&chain,[0.;3],[0.,0.,1.])?;
                    check(forward[1].abs()<0.0001 && chain.len()==4,"upright original lever lock required")?;
                    return Ok(Some(Self{root,yaw:forward[0].atan2(forward[2])}))
                }
            }
        }
        Err("lever position ancestry cycle".into())
    }
    /// Release the authored lock. Normal movement is disabled during scene handoff,
    /// so give gravity a bounded floor contact before the grounded transport starts.
    pub fn release(self,walk:&mut Walk)->F<()>{
        if walk.grounded{return Ok(())}
        let limit=walk.s.player.step_offset;
        if let Some(floor)=walk.sweep(DOWN,limit)? {
            if !floor.initial_penetration &&
               floor.collider_normal_world[1]>=walk.s.player.slope_limit_degrees.to_radians().cos(){
                walk.hit(mul(DOWN,(floor.distance_m-GAP).max(0.)),false)?;
            }
        }
        walk.ground_check()
    }
    /// Unity's locked body uses a clamped dt*20 Lerp. The Rust character stays on
    /// the physically reachable side of real collision geometry (no noclip).
    pub fn advance(self, walk:&mut Walk, dt:f32)->F<()>{
        if walk.indoor.is_some(){return Err("cannot lock ship lever while in dungeon".into())}
        if walk.gait.crouching && !walk.stand_ceiling()? {
            walk.gait.crouching=false;
            walk.gait_writes.push(lre_original_player_animator::Write::Bool("crouching",false));
        }
        walk.stance_dimensions()?;
        let f=(dt*20.).clamp(0.,1.);
        let before=walk.origin();
        let delta=mul(sub(self.root,before),f);
        // Do not move from an already-intersecting body into new geometry.
        let distance=length(delta);
        if distance>0.000001 {
            let dir=unit(delta)?;
            let hit=walk.sweep(dir,distance)?;
            let step=match hit {
                Some(h) if h.initial_penetration=>0.,
                Some(h)=>(h.distance_m-GAP).max(0.).min(distance),
                None=>distance,
            };
            let next=add(walk.center,mul(dir,step));
            if walk.s.world.overlaps_capsule(next,walk.dims(),walk.collision)?.is_empty()
                && walk.outdoor_clear(next)?{
                walk.center=next;
            }
        }
        let yaw=walk.camera_horizontal[0].atan2(walk.camera_horizontal[2]);
        let diff=(self.yaw-yaw+std::f32::consts::PI).rem_euclid(std::f32::consts::TAU)-std::f32::consts::PI;
        let half=yaw*0.5; let dest=(yaw+diff)*0.5;
        // Normalized quaternion interpolation, as in Quaternion.Lerp.
        let (s,c)=half.sin_cos(); let (t,u)=dest.sin_cos();
        let x=s+(t-s)*f; let w=c+(u-c)*f; let n=x.hypot(w);
        walk.camera_horizontal=[2.*x*w/(n*n),0.,(w*w-x*x)/(n*n)];
        walk.force=[0.;3];
        walk.ground_check()?;
        if std::env::var_os("LRE_QA_LEVER_TRACE").is_some() {
            eprintln!("LRE_LEVER_LOCK {}",json!({"anchor":self.root,"root":walk.origin(),"authored_body_yaw":self.yaw,
                "body_yaw":walk.camera_horizontal[0].atan2(walk.camera_horizontal[2]),"error_m":length(sub(self.root,walk.origin()))}));
        }
        Ok(())
    }
}