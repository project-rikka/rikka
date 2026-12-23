use discord_krisp::{FRAME, Module, SAMPLE_RATE, Sdk};

const FRAMES: usize = 300;

fn sdk() -> Sdk {
    let module = Module::cached(std::path::Path::new(
        &std::env::var_os("RIKKA_DISCORD_KRISP").expect("the test names the module"),
    ))
    .unwrap();
    let working = std::env::temp_dir().join("krisp");
    Sdk::load(&module, &working).unwrap()
}

fn noise(state: &mut u32) -> f32 {
    *state = state.wrapping_mul(1_664_525).wrapping_add(1_013_904_223);
    (*state >> 8) as f32 / (1 << 24) as f32 * 2.0 - 1.0
}

fn voice(index: usize) -> f32 {
    let time = index as f32 / SAMPLE_RATE as f32;
    let syllables = 0.5 + 0.5 * (std::f32::consts::TAU * 3.0 * time).sin();
    let pitch = std::f32::consts::TAU * 180.0 * time;
    syllables * (0.3 * pitch.sin() + 0.15 * (2.0 * pitch).sin() + 0.08 * (3.0 * pitch).sin())
}

fn power_db(samples: &[f32]) -> f32 {
    let energy = samples.iter().map(|sample| sample * sample).sum::<f32>() / samples.len() as f32;
    10.0 * energy.max(1e-12).log10()
}

#[test]
fn krisp_nc_removes_noise_keeps_speech() {
    let sdk = sdk();
    let mut cleaner = sdk.noise_cleaner().unwrap();
    let mut state = 7;
    let (mut noise_in, mut noise_out, mut voice_in, mut voice_out) =
        (Vec::new(), Vec::new(), Vec::new(), Vec::new());
    for index in 0..FRAMES {
        let speaking = index >= FRAMES / 2;
        let mut frame = [0.0; FRAME];
        for (offset, sample) in frame.iter_mut().enumerate() {
            let voiced = if speaking {
                voice(index * FRAME + offset)
            } else {
                0.0
            };
            *sample = 0.1 * noise(&mut state) + voiced;
        }
        let before = frame;
        cleaner.process(&mut frame).unwrap();
        match (speaking, index % (FRAMES / 2) >= 50) {
            (false, true) => {
                noise_in.extend_from_slice(&before);
                noise_out.extend_from_slice(&frame);
            }
            (true, true) => {
                voice_in.extend_from_slice(&before);
                voice_out.extend_from_slice(&frame);
            }
            _ => {}
        }
    }

    let removed = power_db(&noise_in) - power_db(&noise_out);
    let voice_loss_db = power_db(&voice_in) - power_db(&voice_out);
    assert!(
        removed > 30.0,
        "Krisp removes only {removed:.1} dB of noise"
    );
    assert!(
        voice_loss_db < 3.0,
        "Krisp takes {voice_loss_db:.1} dB off the voice"
    );
}
