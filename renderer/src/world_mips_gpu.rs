//! Opt-in hardware readback. Uses the same upload and sampler as the playable
//! world, no window, audio device, save or on-disk asset is created.
use super::*;
#[test]
#[ignore = "requires a real Vulkan/DX12 adapter; run explicitly on development hardware"]
fn world_mips_gpu_readback() {
    let backends=match std::env::var("LRE_MIP_QA_API").as_deref() {
        Ok("dx12") => g::Backends::DX12, _ => g::Backends::VULKAN
    };
    let instance=g::Instance::new(&g::InstanceDescriptor{backends,..Default::default()});
    let a=pollster::block_on(instance.request_adapter(&g::RequestAdapterOptions{
        power_preference:g::PowerPreference::HighPerformance,force_fallback_adapter:false,
        compatible_surface:None
    })).expect("real graphics adapter required for this explicit test");
    let (d,q)=pollster::block_on(a.request_device(&g::DeviceDescriptor{..Default::default()})).unwrap();
    let shader=d.create_shader_module(g::ShaderModuleDescriptor{
        label:Some("mip chain readback witness"),
        source:g::ShaderSource::Wgsl(r#"
        @group(0) @binding(0) var img:texture_2d<f32>;
        @group(0) @binding(1) var smp:sampler;
        @group(0) @binding(2) var<storage,read_write> result:array<f32,4>;
        @compute @workgroup_size(1) fn main() {
            result[0]=f32(textureNumLevels(img));
            result[1]=textureSampleLevel(img,smp,vec2<f32>(0.25),0.0).r;
            result[2]=textureSampleLevel(img,smp,vec2<f32>(0.25),0.5).r;
            result[3]=textureSampleLevel(img,smp,vec2<f32>(0.25),100.0).r;
        }"#.into()),
    });
    let cp=d.create_compute_pipeline(&g::ComputePipelineDescriptor{
        label:None,layout:None,module:&shader,entry_point:Some("main"),
        compilation_options:Default::default(),cache:None,
    });
    let sampler=make_world_sampler(&d);
    let probe=|w:u32,h:u32,raw:&[u8]| -> Vec<f32> {
        let v=put_tex(&d,&q,w,h,raw);
        let storage=d.create_buffer(&g::BufferDescriptor{label:None,size:16,usage:g::BufferUsages::STORAGE|g::BufferUsages::COPY_SRC,mapped_at_creation:false});
        let read=d.create_buffer(&g::BufferDescriptor{label:None,size:16,usage:g::BufferUsages::MAP_READ|g::BufferUsages::COPY_DST,mapped_at_creation:false});
        let bg=d.create_bind_group(&g::BindGroupDescriptor{label:None,layout:&cp.get_bind_group_layout(0),entries:&[
            g::BindGroupEntry{binding:0,resource:g::BindingResource::TextureView(&v)},
            g::BindGroupEntry{binding:1,resource:g::BindingResource::Sampler(&sampler)},
            g::BindGroupEntry{binding:2,resource:storage.as_entire_binding()},]});
        let mut enc=d.create_command_encoder(&Default::default());
        {let mut pass=enc.begin_compute_pass(&g::ComputePassDescriptor{label:None,timestamp_writes:None});
        pass.set_pipeline(&cp);pass.set_bind_group(0,&bg,&[]);pass.dispatch_workgroups(1,1,1);}
        enc.copy_buffer_to_buffer(&storage,0,&read,0,16);q.submit([enc.finish()]);
        let (tx,rx)=std::sync::mpsc::channel();
        read.slice(..).map_async(g::MapMode::Read,move|r|tx.send(r).unwrap());
        d.poll(g::PollType::Wait).unwrap();rx.recv().unwrap().unwrap();
        let bytes=read.slice(..).get_mapped_range();
        bytemuck::cast_slice::<u8,f32>(&bytes).to_vec()
    };
    let mut pix:Vec<_>=[0u8,255,255,0].into_iter().flat_map(|v|[v,v,v,255]).collect();
    let p=probe(2,2,&pix);
    assert_eq!(p[0],2.0); assert!(p[1].abs()<0.001);
    assert!((p[2]-0.25).abs()<0.004 && (p[3]-0.5).abs()<0.005,"{p:?}");
    pix[3]=0; let frozen=probe(2,2,&pix);
    assert_eq!(frozen,vec![1.,0.,0.,0.]);
    println!("adapter={:?} checker={p:?} cutout={frozen:?}",a.get_info());
    let dir=Path::new(env!("CARGO_MANIFEST_DIR")).join("../assets/ship-visible-interior-fixture/textures");
    let mut files:Vec<_>=std::fs::read_dir(dir).unwrap().map(|e|e.unwrap().path())
        .filter(|p|p.extension().is_some_and(|e|e=="png")).collect();files.sort();
    let (mut opaque,mut cutout,mut largest)=(0,0,0);
    for path in files {
        let (w,h,raw)=load_png(&path).unwrap();
        let n=world_mips::mip_count(w,h,&raw);
        if n>1 { opaque+=1; } else {cutout+=1;}
        if n>largest && n>1 {
            let gpu=probe(w,h,&raw);assert_eq!(gpu[0],n as f32);
            // Compare to an independently calculated global linear-light mean;
            // allow less than two linear percent for 8-bit per-stage rounding.
            let expected=raw.chunks_exact(4).map(|p|{
                let v=f64::from(p[0])/255.;
                if v<=0.04045 {v/12.92} else {((v+0.055)/1.055).powf(2.4)}
            }).sum::<f64>()/f64::from(w)/f64::from(h);
            assert!((f64::from(gpu[3])-expected).abs()<0.02,"{}: {} vs {expected}",path.display(),gpu[3]);
            println!("file={} size={w}x{h} levels={n} tail={} reference={expected}",path.file_name().unwrap().to_string_lossy(),gpu[3]);
            largest=n;
        }
    }
    assert!(opaque>0);println!("ship texture directory: opaqueWithMips={opaque} retainedSingleLevel={cutout} maxLevels={largest}");
}