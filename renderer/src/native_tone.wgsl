// Independent public renderer tone operator. Simple bounded rational rolloff;
// it neither consumes nor claims any original game grading curve or LUT.
struct NativeTone { settings: vec4f };
fn native_tone(value:f32,c:NativeTone)->f32 {
    let linear=max(0.0,value*c.settings.x);
    return linear/(1.0+linear);
}