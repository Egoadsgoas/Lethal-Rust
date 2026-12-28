//! Source-only Windows launcher for explicitly authorised local material.
//! Does not download/extract game resources, copy protected audio, install runtimes or spoof Steam.
mod paths;mod steam;mod sha;mod profile;mod manifest;
use paths::R;
use std::{path::{Path,PathBuf},collections::{BTreeMap,BTreeSet},io::{Read,Seek,SeekFrom,Write},fs::{self,OpenOptions}};
use serde_json::{json,Value};
const DOTNET_URL:&str="https://dotnet.microsoft.com/en-us/download/dotnet/10.0";
const PLAY:&[&str]=&["--main-menu","--width","1280","--height","720","--mission","--spot-shadow","--source-screen","--source-visor","--source-hud","--source-sponge","--source-torch","--source-arms","--source-interior","--source-return","--source-intro","--source-crt","--source-inventory","--source-camera-mask"];
const BASE_REQUIRED:&[&str]=&[
 "assets/ship-static-fixture/manifest.json","assets/ship-visible-interior-fixture/manifest.json",
 "assets/ship-collision-fixture/manifest.json","assets/original-gameplay-serialized.json",
 "renderer/private-output/source-camera-6903.json","renderer/terminal-canvas.json","ship-walk/private-output/source-interaction.json",
 "menu/private/original-ui.json","menu/private/renderer-contract.json",
];
fn help(){println!("Lethal Rust / private local launcher (review preview)\n\n\
  lethal-rust-launcher doctor [--game-root PATH | --steam-root PATH] [--dotnet-root PATH] [--json]\n\
  lethal-rust-launcher prepare [--game-root PATH | --steam-root PATH] --export-root PATH --manifest PATH --confirm-local [--cache-root PATH]\n\
  lethal-rust-launcher play [--game-root PATH | --steam-root PATH] --client PATH --client-sha256 TRUSTED_SHA256 [--cache-root PATH] [--lang ru|en] [--preset low|medium|ultra] [--dry-run | --qa-hidden-menu]\n\n\
  Подготовка импортирует только уже экспортированные локальные данные.\n\
  Preparation only imports explicitly authorised, already-exported private data. No one-click original extraction exists.\n\
  No soundtrack/voice extraction, Steam identity spoofing, mod injection, downloads or operating-system changes.\n\
  Export manifest: schema 1, exact source_profile (doctor), files with path, bytes, sha256.\n\
  Cache default: current user's LOCALAPPDATA/LethalRust/PrivateCache.\n\
  Offline native client; optional .NET bridge disabled until a separately verified portable runtime exists.")}
#[derive(Default)]
struct Args{values:BTreeMap<String,String>,flags:BTreeSet<String>}
impl Args{
 fn parse(command:&str,items:Vec<String>)->R<Self>{
  let mut a=Self::default();let mut it=items.into_iter();let (values,flags):(&[&str],&[&str])=match command{
   "doctor"=>(&["--game-root","--steam-root","--dotnet-root"],&["--json"]),
   "prepare"=>(&["--game-root","--steam-root","--export-root","--manifest","--cache-root"],&["--confirm-local"]),
   "play"=>(&["--game-root","--steam-root","--client","--client-sha256","--cache-root","--lang","--preset"],&["--dry-run","--qa-hidden-menu"]),
   _=>return Err("unknown command; use help".into())
  };
  while let Some(k)=it.next(){if flags.contains(&k.as_str()){if !a.flags.insert(k){return Err("duplicate flag".into())}}
   else if values.contains(&k.as_str()){let v=it.next().filter(|v|!v.is_empty()&&!v.starts_with("--")).ok_or_else(||format!("{k} needs a value"))?;if a.values.insert(k,v).is_some(){return Err("duplicate option".into())}}
   else{return Err(format!("unknown option: {k}"))}
  }
  if a.values.contains_key("--steam-root")&&a.values.contains_key("--game-root"){return Err("use --game-root OR --steam-root".into())}
  Ok(a)
 }
 fn get(&self,key:&str)->Option<&str>{self.values.get(key).map(|s|s.as_str())}
 fn req(&self,key:&str)->R<&str>{self.get(key).ok_or_else(||format!("{key} required"))}
 fn path(&self,key:&str)->Option<&Path>{self.get(key).map(Path::new)}
 fn wanted(&self,key:&str)->bool{self.flags.contains(key)}
 fn cache(&self)->R<PathBuf>{self.path("--cache-root").map(ToOwned::to_owned).or_else(||std::env::var_os("LOCALAPPDATA").map(|p|PathBuf::from(p).join("LethalRust/PrivateCache"))).filter(|p|p.is_absolute()).ok_or("absolute --cache-root or LOCALAPPDATA required".into())}
}
fn candidates(a:&Args)->R<(Vec<steam::Candidate>,Vec<String>)>{if let Some(p)=a.path("--game-root"){Ok((vec![steam::manual(p)?],vec![]))}else{Ok(steam::find(a.path("--steam-root")))}}
fn choose(a:&Args)->R<PathBuf>{
 let(candidates,issues)=candidates(a)?;if candidates.is_empty(){return Err(format!("Lethal Company installation not found. Use an authorised local --game-root. {}",issues.join("; ")))}
 let mut pass=vec![];let mut err=vec![];for c in candidates{match profile::verify(&c.path){Ok(_)=>pass.push(c.path),Err(e)=>err.push(format!("{}: {e}",c.path.display()))}}
 match pass.len(){1=>Ok(pass.remove(0)),0=>Err(err.join("; ")),_=>Err("multiple matching local installations; choose --game-root explicitly".into())}
}
fn runtime(a:&Args)->Value{
 let root=a.path("--dotnet-root").map(ToOwned::to_owned).or_else(||std::env::var_os("ProgramFiles").map(|v|PathBuf::from(v).join("dotnet")));
 let exact=root.as_deref().is_some_and(|p|paths::file(&p.join("host/fxr/10.0.16/hostfxr.dll")).is_ok()&&paths::dir(&p.join("shared/Microsoft.NETCore.App/10.0.16")).is_ok()&&paths::file(&p.join("shared/Microsoft.NETCore.App/10.0.16/coreclr.dll")).is_ok());
 json!({"required_optional_version":"Microsoft.NETCore.App 10.0.16 x64","exact_files_present":exact,"bridge_enabled":false,"portable_bridge_verified":false,"action_if_missing":"If a future verified first-party bridge is needed, manually install the official .NET Runtime 10.0.16 x64 if available. No installer is run here.","official_download":DOTNET_URL})
}
fn doctor(a:&Args)->R<i32>{
 let(candidates,issues)=candidates(a)?;let mut out=vec![];let mut ok=0;
 for c in candidates{let result=profile::verify(&c.path);if result.is_ok(){ok+=1}
  out.push(json!({"installation":c,"matches_supported_source":result.is_ok(),"fingerprinted_files":result.as_ref().ok(),"reason":result.err()}))}
 let j=json!({"status":if ok==0{"unsupported_or_missing"}else if ok>1{"manual_selection_required"}else{"source_compatible"},"supported_profile":profile::id()?,"candidates":out,"discovery_diagnostics":issues,"prepare":"Import already-exported authorised private data via explicit manifest/hash. Automatic extraction unavailable.","audio":"No music/voice copied. Optional user-owned audio must be provided manually in private user media profile.","dotnet":runtime(a),"steam_multiplayer":"Not implemented by launcher; no Steam identity spoofing or mod/DLL compatibility promise."});
 println!("{}",serde_json::to_string_pretty(&j).map_err(|e|e.to_string())?);Ok(if ok==1{0}else{2})
}
fn trusted_client(p:&Path,digest:&str)->R<PathBuf>{
 if !sha::valid(digest){return Err("trusted client SHA256 (from authenticated build/release separately) required".into())}
 let p=paths::file(p)?;if !p.file_name().and_then(|n|n.to_str()).is_some_and(|n|n.eq_ignore_ascii_case("lre_ship_client.exe")){return Err("explicit first-party lre_ship_client.exe required".into())}
 if !sha::file(&p)?.eq_ignore_ascii_case(digest){return Err("client executable hash mismatch; refusing launch".into())}
 let mut f=fs::File::open(&p).map_err(|e|e.to_string())?;let mut hdr=[0u8;64];f.read_exact(&mut hdr).map_err(|e|e.to_string())?;
 if &hdr[..2]!=b"MZ"{return Err("client is not a Windows PE binary".into())}
 let off=u32::from_le_bytes(hdr[60..64].try_into().unwrap())as u64;
 if off<64||off>1024*1024{return Err("invalid PE headers".into())}
 let mut pe=[0u8;6];f.seek(SeekFrom::Start(off)).and_then(|_|f.read_exact(&mut pe)).map_err(|e|e.to_string())?;
 if &pe[..4]!=b"PE\0\0"||pe[4..6]!=0x8664u16.to_le_bytes(){return Err("x86-64 PE client required".into())}
 Ok(p)
}
fn system_lang()->&'static str{
 #[cfg(windows)] {#[link(name="kernel32")]unsafe extern "system"{fn GetUserDefaultUILanguage()->u16;}if unsafe{GetUserDefaultUILanguage()}&0x3ff==0x19{return "Ru"}}
 "En"
}
fn preset(value:&str)->R<(u8,u16,bool,u16)>{match value{ "low"=>Ok((2,75,false,250)),"medium"=>Ok((3,85,true,0)),"ultra"=>Ok((5,150,true,1000)),_=>Err("graphics preset must be low, medium, or ultra".into())}}
fn profile_value(data_root:&Path,p:&str,lang:Option<&str>)->R<Value>{
 let (idx,scale,aa,view)=preset(p)?;
 let dir=data_root.join("user-settings");
 let path=dir.join("native-menu-v3.json");
 let mut conf=if path.exists(){let bytes=paths::read_limit(&path,4096)?;
 let v:Value=serde_json::from_slice(&bytes).map_err(|_|"existing settings are damaged; not overwriting them")?;
 if v["version"]!=2||!v.is_object(){return Err("unsupported existing settings; not overwriting them".into())}v
 }else if dir.join("native-menu-v2.json").exists()||dir.join("native-menu-v1.json").exists(){return Err("older settings profile exists; let the native client migrate it before using launcher preset".into())}
 else{json!({"version":2,"window":[1280,720],"borderless":false,"clear":true,"aa":true,"fov_offset":0,"volume":100,"intro_announcer":true,"sensitivity":100,"invert_y":false,"keys":(0u8..13).collect::<Vec<_>>(),"preset":4,"custom_picture":null,"scale":100,"exposure":0,"gamma":100,"contrast":100,"vsync":true,"fps_limit":60,"visor_opacity":100,"language":system_lang(),"view_range":0,"ship_shadows":true,"march_pbr":false})};
 for (k,v)in [("preset",json!(idx)),("clear",json!(true)),("aa",json!(aa)),("scale",json!(scale)),("exposure",json!(0)),("gamma",json!(100)),("contrast",json!(100)),("view_range",json!(view)),("ship_shadows",json!(true)),("march_pbr",json!(false))]{conf[k]=v;}
 if let Some(l)=lang{conf["language"]=json!(if l=="ru"{"Ru"}else{"En"});}
 Ok(conf)
}
fn write_profile(root:&Path,v:&Value)->R<()>{
 let path=paths::ensure_dir(&root.join("user-settings"))?.join("native-menu-v3.json");
 if path.exists(){paths::file(&path)?;}
 let nonce=std::time::SystemTime::now().duration_since(std::time::UNIX_EPOCH).map_err(|e|e.to_string())?.as_nanos();
 let tmp=path.with_file_name(format!(".launcher-{}-{nonce}.tmp",std::process::id()));
 let mut f=OpenOptions::new().create_new(true).write(true).open(&tmp).map_err(|e|e.to_string())?;
 f.write_all(&serde_json::to_vec_pretty(v).map_err(|e|e.to_string())?).and_then(|_|f.sync_all()).map_err(|e|e.to_string())?;
 drop(f);fs::rename(tmp,path).map_err(|e|format!("settings commit refused: {e}"))
}
fn client_args(root:&Path,qa:bool)->Vec<String>{
 let mut args=std::iter::once("--root".to_string()).chain(std::iter::once(root.to_string_lossy().into_owned())).chain(PLAY.iter().map(|s|s.to_string())).collect::<Vec<_>>();
 if qa {
  // Native menu smoke advances the 960x540 preset to 1280x720, then 1920x1080.
  // Normal player launch continues to use the unchanged 1280x720 starting profile.
  let w=args.iter().position(|v|v=="--width").expect("fixed PLAY width")+1;args[w]="960".into();
  let h=args.iter().position(|v|v=="--height").expect("fixed PLAY height")+1;args[h]="540".into();
  args.push("--hidden-menu-smoke".into());
 }
 args
}
fn play(a:&Args)->R<i32>{
 // Require the real source and all imported data to still match. No fallback to dev checkout.
 let game=choose(a)?;
 let (root,_)=manifest::inspect(&a.cache()?)?;
 let client=trusted_client(Path::new(a.req("--client")?),a.req("--client-sha256")?)?;
 paths::disjoint(&root,&game)?;paths::disjoint(&client,&root)?;
 let mut missing=vec![];for p in BASE_REQUIRED{if paths::file(&root.join(p)).is_err(){missing.push(*p)}}
 if !missing.is_empty(){return Err(format!("verified import does not contain basic client-required data; cannot claim playable client: {}",missing.join(", ")))}
 let lang=a.get("--lang");if lang.is_some_and(|l|l!="ru"&&l!="en"){return Err("language must be ru or en".into())}
 let settings=a.get("--preset").map(|p|profile_value(&root,p,lang)).transpose()?;
 let qa=a.wanted("--qa-hidden-menu");if qa&&settings.is_some(){return Err("hidden menu QA does not modify user presets; omit --preset".into())}
 if qa && ["user-settings","native-campaign-slots","progress-save/native-slots","user-media"].iter().any(|d|root.join(d).exists()){
  return Err("hidden menu QA needs a disposable prepared cache without any existing player settings, saves, or user media".into())
 }
 let args=client_args(&root,qa);
 if a.wanted("--dry-run"){println!("{}",json!({"status":"launch_preflight_only","client":client,"args":args,"language":lang,"graphics":a.get("--preset"),"bridge_enabled":false,"no_profile_write":true,"no_process_started":true}));return Ok(0)}
 if let Some(v)=settings{write_profile(&root,&v)?}
 let mut cmd=std::process::Command::new(client);cmd.args(&args).current_dir(&root);
 for(k,_)in std::env::vars_os(){let s=k.to_string_lossy().to_ascii_uppercase();if ["LRE_","DOTNET_","CORECLR_","COMPLUS_","COR_"].iter().any(|p|s.starts_with(p)){cmd.env_remove(k);}}
 if let Some(l)=lang{cmd.env("LRE_LANGUAGE",l);}
 cmd.env("LRE_TERMINAL_HOST","0");
 if qa {
  cmd.env("LRE_MEDIA_DEVICE","0");
  let mut child=cmd.spawn().map_err(|e|format!("verified hidden menu QA startup failed: {e}"))?;
  let deadline=std::time::Instant::now()+std::time::Duration::from_secs(60);
  loop {
   if let Some(status)=child.try_wait().map_err(|e|e.to_string())?{return Ok(status.code().unwrap_or(1))}
   if std::time::Instant::now()>=deadline {let _=child.kill();let _=child.wait();return Err("hidden menu QA exceeded 60s; only this launcher-owned test child was stopped".into())}
   std::thread::sleep(std::time::Duration::from_millis(100));
  }
 }
 let status=cmd.status().map_err(|e|format!("verified client launch failed: {e}"))?;Ok(status.code().unwrap_or(1))
}
fn run()->R<i32>{
 let mut args=std::env::args().skip(1);let command=args.next().unwrap_or_else(||"help".into());
 if matches!(command.as_str(),"help"|"-h"|"--help"){help();return Ok(0)}
 let a=Args::parse(&command,args.collect())?;
 match command.as_str(){
 "doctor"=>doctor(&a),
 "prepare"=>{
  if !a.wanted("--confirm-local"){return Err("No automatic extraction is implemented. Provide an already-exported authorised local manifest and --confirm-local.".into())}
  let game=choose(&a)?;let(p,r)=manifest::prepare(&game,Path::new(a.req("--export-root")?),Path::new(a.req("--manifest")?),&a.cache()?,true)?;
  println!("{}",json!({"status":"verified_private_import_only","private_cache":p,"receipt":r,"playable_not_certified":true,"automatic_exporter_available":false}));Ok(0)
 },
 "play"=>play(&a),_=>unreachable!()
 }
}
fn main(){let code=match run(){Ok(c)=>c,Err(e)=>{eprintln!("Lethal Rust launcher: {e}");2}};std::process::exit(code)}
#[cfg(test)]mod tests{
 use super::*;
 #[test]fn options_fail_closed(){assert!(Args::parse("play",vec!["--root".into(),"X".into()]).is_err());assert!(Args::parse("doctor",vec!["--game-root".into(),"X".into(),"--steam-root".into(),"Y".into()]).is_err());assert!(Args::parse("play",vec!["--lang".into(),"--dry-run".into()]).is_err());assert!(Args::parse("play",vec!["--qa-hidden-menu".into()]).unwrap().wanted("--qa-hidden-menu"));assert!(Args::parse("doctor",vec!["--qa-hidden-menu".into()]).is_err());let p=Path::new(r"C:\private cache");let normal=client_args(p,false);let qa=client_args(p,true);for (args,w,h,hidden)in [(&normal,"1280","720",false),(&qa,"960","540",true)]{assert_eq!(args[1],p.to_string_lossy());assert!(args.windows(2).any(|p|p[0]=="--width"&&p[1]==w));assert!(args.windows(2).any(|p|p[0]=="--height"&&p[1]==h));assert_eq!(args.iter().any(|a|a=="--hidden-menu-smoke"),hidden);}}
 #[test]fn native_presets(){assert_eq!(preset("low").unwrap(),(2,75,false,250));assert_eq!(preset("medium").unwrap(),(3,85,true,0));assert_eq!(preset("ultra").unwrap(),(5,150,true,1000));assert!(preset("unknown").is_err());}
}
