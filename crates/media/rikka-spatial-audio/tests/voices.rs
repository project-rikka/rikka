use glam::Vec3;
use rikka_pan::{Channels, StereoMatrix};
use rikka_spatial_audio::{
    Attenuation, DistanceModel, Input, Panning, QUANTUM, SpatialPlacement, SpatialVoice,
    StereoPlacement, StereoVoice,
};

use crate::synthetic::{self, ears, largest_step, noise};

const PIECES: [usize; 5] = [1, 50, 77, 13, 115];

fn spatial(quantum: usize) -> SpatialPlacement {
    let angle = quantum as f32 * 0.37;
    SpatialPlacement {
        position: Vec3::new(angle.sin(), 0.2 * angle.cos(), -angle.cos())
            * (1.0 + quantum as f32 * 0.1),
        panning: if quantum % 7 < 4 {
            Panning::Hrtf
        } else {
            Panning::EqualPower
        },
        ..SpatialPlacement::default()
    }
}

fn stereo(quantum: usize) -> StereoPlacement {
    StereoPlacement {
        pan: (quantum as f32 * 0.9).sin(),
        distance: 1.0 + quantum as f32 * 0.5,
        gain: 0.8,
        ..StereoPlacement::default()
    }
}

fn by_quanta<P>(
    input: &[f32],
    channels: usize,
    placement: impl Fn(usize) -> P,
    mut mix: impl FnMut(&[f32], &mut [f32], &P),
) -> Vec<f32> {
    let mut output = vec![0.0; input.len() / channels * 2];
    for (quantum, (input, output)) in input
        .chunks(QUANTUM * channels)
        .zip(output.chunks_mut(QUANTUM * 2))
        .enumerate()
    {
        mix(input, output, &placement(quantum));
    }
    output
}

fn in_pieces<P>(
    input: &[f32],
    channels: usize,
    placement: impl Fn(usize) -> P,
    mut mix: impl FnMut(&[f32], &mut [f32], &P),
) -> Vec<f32> {
    let frames = input.len() / channels;
    let mut output = vec![0.0; frames * 2];
    let mut frame = 0;
    for piece in PIECES.iter().cycle() {
        if frame == frames {
            break;
        }
        let end = (frame + piece)
            .min(frames)
            .min((frame / QUANTUM + 1) * QUANTUM);
        mix(
            &input[frame * channels..end * channels],
            &mut output[frame * 2..end * 2],
            &placement(frame / QUANTUM),
        );
        frame = end;
    }
    output
}

#[test]
fn spatial_output_is_independent_of_how_calls_split_the_input() {
    let hrtf = synthetic::hrtf();
    let input = noise(QUANTUM * 30 + 17);
    let mut whole = SpatialVoice::new(Some(hrtf.clone()));
    let expected = by_quanta(&input, 1, spatial, |input, output, placement| {
        whole.mix(Input::Mono(input), output, placement);
    });
    let mut split = SpatialVoice::new(Some(hrtf));
    let found = in_pieces(&input, 1, spatial, |input, output, placement| {
        split.mix(Input::Mono(input), output, placement);
    });
    assert_eq!(found, expected);
}

#[test]
fn stereo_output_is_independent_of_how_calls_split_the_input() {
    let input = noise(2 * (QUANTUM * 20 + 5));
    let mut whole = StereoVoice::new();
    let expected = by_quanta(&input, 2, stereo, |input, output, placement| {
        whole.mix(Input::Stereo(input), output, placement);
    });
    let mut split = StereoVoice::new();
    let found = in_pieces(&input, 2, stereo, |input, output, placement| {
        split.mix(Input::Stereo(input), output, placement);
    });
    assert_eq!(found, expected);
}

#[test]
fn reset_voices_render_like_new_ones() {
    let hrtf = synthetic::hrtf();
    let input = noise(QUANTUM * 6);
    let render = |voice: &mut SpatialVoice| {
        by_quanta(&input, 1, spatial, |input, output, placement| {
            voice.mix(Input::Mono(input), output, placement);
        })
    };
    let mut voice = SpatialVoice::new(Some(hrtf.clone()));
    let first = render(&mut voice);
    voice.reset();
    assert_eq!(render(&mut voice), first);
    assert_eq!(render(&mut SpatialVoice::new(Some(hrtf))), first);
}

#[test]
fn stereo_voice_starts_at_its_placement_and_glides_to_the_next() {
    let input = vec![1.0; QUANTUM * 3];
    let attenuation = Attenuation::new(DistanceModel::Inverse, 1.0, 100.0, 1.0).expect("valid");
    let first = StereoPlacement {
        pan: -1.0,
        distance: 2.0,
        attenuation,
        gain: 1.0,
    };
    let second = StereoPlacement { pan: 1.0, ..first };
    let mut voice = StereoVoice::new();
    let mut output = vec![0.0; input.len() * 2];
    let (head, tail) = output.split_at_mut(QUANTUM * 2);
    voice.mix(Input::Mono(&input[..QUANTUM]), head, &first);
    voice.mix(Input::Mono(&input[QUANTUM..]), tail, &second);
    let [left, right] = ears(&output);
    assert!(left[..QUANTUM].iter().all(|&sample| sample == 0.5));
    assert!(right[..QUANTUM].iter().all(|&sample| sample == 0.0));
    let end = StereoMatrix::balance(1.0, Channels::Mono).scaled(0.5);
    assert!((left[2 * QUANTUM - 1] - end.left[0]).abs() < 1e-6);
    assert!((right[2 * QUANTUM - 1] - end.right[0]).abs() < 1e-6);
    assert!(largest_step(&left) <= 0.5 / QUANTUM as f32 * 1.01);
    assert!(largest_step(&right) <= 0.5 / QUANTUM as f32 * 1.01);
}

#[test]
fn spatial_voice_without_hrtf_pans_with_equal_power() {
    let input = noise(QUANTUM * 2);
    let position = Vec3::new(1.0, 0.0, -1.0) * 2.0;
    let placement = SpatialPlacement {
        position,
        panning: Panning::Hrtf,
        ..SpatialPlacement::default()
    };
    let mut output = vec![0.0; input.len() * 2];
    SpatialVoice::new(None).mix(Input::Mono(&input), &mut output, &placement);
    let gains =
        StereoMatrix::equal_power(45.0).scaled(Attenuation::default().gain(position.length()));
    for (frame, sample) in input.iter().enumerate() {
        assert!((output[2 * frame] - sample * gains.left[0]).abs() < 1e-6);
        assert!((output[2 * frame + 1] - sample * gains.right[0]).abs() < 1e-6);
    }
}
