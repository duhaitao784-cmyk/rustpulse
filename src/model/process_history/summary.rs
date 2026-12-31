//! 摘要仅使用当前保留的同一进程实例的采样。
use super::{Readings, SamplePoint};
use crate::model::MAX_SAMPLE_GAP;

#[derive(Debug, Default, PartialEq)]
pub struct Summary {
    pub cpu_peak: Option<f32>,
    pub cpu_average: Option<f32>,
    pub memory_peak: Option<u64>,
    pub read_bytes: Option<u64>,
    pub write_bytes: Option<u64>,
}

impl Summary {
    pub fn from_samples(samples: &[SamplePoint]) -> Self {
        let mut count = 0;
        let mut sum = 0.0;
        let mut peak = 0.0_f32;
        for cpu in samples.iter().filter_map(|s| valid(s.readings.cpu_percent)) {
            count += 1;
            sum += f64::from(cpu);
            peak = peak.max(cpu);
        }
        Self {
            cpu_peak: (count > 0).then_some(peak),
            cpu_average: (count > 0).then(|| (sum / f64::from(count)) as f32),
            memory_peak: samples.iter().filter_map(|s| s.readings.memory_bytes).max(),
            read_bytes: total_bytes(samples, |r| r.read_bytes_sec),
            write_bytes: total_bytes(samples, |r| r.write_bytes_sec),
        }
    }
}

fn valid(value: Option<f32>) -> Option<f32> {
    value.filter(|v| v.is_finite() && *v >= 0.0)
}

// 本次速率对应上一采样到本次采样的区间。首点之前及漏采期间的流量不计入摘要。
fn total_bytes(samples: &[SamplePoint], rate: impl Fn(Readings) -> Option<f32>) -> Option<u64> {
    samples
        .windows(2)
        .filter_map(|pair| {
            let elapsed = pair[1].at.checked_duration_since(pair[0].at)?;
            if elapsed.is_zero() || elapsed > MAX_SAMPLE_GAP {
                return None;
            }
            Some(f64::from(valid(rate(pair[1].readings))?) * elapsed.as_secs_f64())
        })
        .reduce(|a, b| a + b)
        .map(|bytes| bytes.round() as u64)
}

#[cfg(test)]
mod tests {
    use super::*;
    use std::time::{Duration, Instant};

    fn point(at: Instant, read: Option<f32>, write: Option<f32>) -> SamplePoint {
        SamplePoint {
            at,
            time: String::new(),
            group: None,
            readings: Readings {
                read_bytes_sec: read,
                write_bytes_sec: write,
                ..Default::default()
            },
        }
    }

    #[test]
    fn valid_cpu_samples_are_equally_weighted_and_zero_is_a_reading() {
        assert_eq!(Summary::from_samples(&[]), Summary::default());
        let start = Instant::now();
        let mut points = [
            point(start, Some(100.0), Some(50.0)),
            point(start + Duration::from_millis(500), None, Some(0.0)),
            point(start + Duration::from_secs(2), None, None),
        ];
        points[0].readings.cpu_percent = Some(0.0);
        points[0].readings.memory_bytes = Some(0);
        points[1].readings.memory_bytes = Some(u64::MAX);
        points[2].readings.cpu_percent = Some(90.0);
        let first = Summary::from_samples(&points[..1]);
        assert_eq!(first.cpu_average, Some(0.0));
        assert_eq!(first.memory_peak, Some(0));
        assert_eq!((first.read_bytes, first.write_bytes), (None, None));
        let all = Summary::from_samples(&points);
        assert_eq!(all.cpu_peak, Some(90.0));
        assert_eq!(all.cpu_average, Some(45.0));
        assert_eq!(all.memory_peak, Some(u64::MAX));
        assert_eq!((all.read_bytes, all.write_bytes), (None, Some(0)));
    }

    #[test]
    fn io_uses_each_interval_once_and_rounds_only_the_total() {
        let start = Instant::now();
        let at = |ms| start + Duration::from_millis(ms);
        let points = [
            point(start, Some(100.0), Some(50.0)),
            point(at(400), Some(1.0), None),
            point(at(1200), Some(0.5), Some(5.0)),
            point(at(2200), None, Some(2.5)),
        ];
        let totals = Summary::from_samples(&points);
        assert_eq!(totals.read_bytes, Some(1));
        assert_eq!(totals.write_bytes, Some(7));
    }

    #[test]
    fn io_skips_gaps_and_duplicate_times_then_resumes_at_the_boundary() {
        let start = Instant::now();
        let gap = start + MAX_SAMPLE_GAP + Duration::from_millis(1);
        let points = [
            point(start, None, None),
            point(start, Some(0.0), Some(0.0)),
            point(gap, Some(900.0), Some(800.0)),
            point(gap + MAX_SAMPLE_GAP, Some(100.0), Some(f32::MAX)),
        ];
        assert_eq!(Summary::from_samples(&points[..3]), Summary::default());
        let totals = Summary::from_samples(&points);
        assert_eq!(totals.read_bytes, Some(180));
        assert_eq!(totals.write_bytes, Some(u64::MAX));
    }

    #[test]
    fn invalid_rates_do_not_turn_missing_values_into_zero() {
        let start = Instant::now();
        let mut points = [
            point(start, None, None),
            point(start + Duration::from_secs(1), Some(-1.0), Some(f32::NAN)),
        ];
        points[1].readings.cpu_percent = Some(f32::INFINITY);
        assert_eq!(Summary::from_samples(&points), Summary::default());
    }
}
