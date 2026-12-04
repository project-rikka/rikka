use std::ffi::OsString;
use std::process::{Command, Stdio};
use std::time::{Duration, Instant};

const CHILD: &str = "RIKKA_STARTUP_BENCH_CHILD";

#[derive(Debug, Default)]
pub struct Sample {
    steps: Vec<(String, Duration)>,
}

impl Sample {
    pub fn time<R>(&mut self, step: impl Into<String>, work: impl FnOnce() -> R) -> R {
        let started = Instant::now();
        let result = std::hint::black_box(work());
        self.steps.push((step.into(), started.elapsed()));
        result
    }

    pub fn repeat<R>(
        &mut self,
        step: impl Into<String>,
        rounds: usize,
        mut work: impl FnMut() -> R,
    ) {
        let mut times: Vec<Duration> = (0..rounds.max(1))
            .map(|_| {
                let started = Instant::now();
                std::hint::black_box(work());
                started.elapsed()
            })
            .collect();
        self.steps.push((step.into(), median(&mut times)));
    }
}

pub fn run(title: &str, samples: usize, child: impl FnOnce(&mut Sample)) {
    if std::env::var_os(CHILD).is_some() {
        let mut sample = Sample::default();
        child(&mut sample);
        for (step, duration) in sample.steps {
            println!("{step}\t{}", duration.as_nanos());
        }
        return;
    }
    let program = std::env::current_exe().expect("the benchmark program's path");
    let arguments: Vec<OsString> = std::env::args_os().skip(1).collect();
    let mut steps: Vec<(String, Vec<Duration>)> = Vec::new();
    for _ in 0..samples {
        let output = Command::new(&program)
            .args(&arguments)
            .env(CHILD, "1")
            .stderr(Stdio::inherit())
            .output()
            .expect("a sample process");
        assert!(
            output.status.success(),
            "a sample failed: {}",
            output.status
        );
        for line in String::from_utf8_lossy(&output.stdout).lines() {
            let Some((step, nanos)) = line.rsplit_once('\t') else {
                println!("{line}");
                continue;
            };
            let duration = Duration::from_nanos(nanos.parse().expect("a sample duration"));
            match steps.iter_mut().find(|(known, _)| known == step) {
                Some((_, times)) => times.push(duration),
                None => steps.push((step.to_owned(), vec![duration])),
            }
        }
    }
    println!("\n### {title} ({samples} processes)\n");
    println!("| step | median ms | min ms | max ms |");
    println!("|---|---:|---:|---:|");
    for (step, mut times) in steps {
        let middle = median(&mut times);
        println!(
            "| {step} | {:.3} | {:.3} | {:.3} |",
            millis(middle),
            millis(times[0]),
            millis(times[times.len() - 1])
        );
    }
}

fn median(times: &mut [Duration]) -> Duration {
    times.sort();
    times[times.len() / 2]
}

fn millis(duration: Duration) -> f64 {
    duration.as_secs_f64() * 1000.0
}
