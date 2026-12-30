//! Keep the lavfi graph stable while sliders move. Runtime commands change named
//! filters, not mpv's entire audio chain. The graph starts neutral at a safe
//! frequency, so a gapless sample-rate change can never initialize a band at Nyquist.
use crate::{LEVEL_FILTER, PlayerError, mpv::Mpv};

const CENTERS: [i64; 10] = [31, 63, 125, 250, 500, 1000, 2000, 4000, 8000, 16000];
pub const EQ_STEP_MS: u64 = 30;
pub const EQ_FLAT_SETTLE_MS: u64 = 180;

pub fn approach(mut current: [i8; 10], target: [i8; 10]) -> [i8; 10] {
    for (value, wanted) in current.iter_mut().zip(target) {
        *value += (wanted - *value).clamp(-2, 2);
    }
    current
}

fn graph() -> String {
    let mut chain = vec!["volume@trim=0dB:precision=double".to_owned()];
    for i in 0..10 {
        chain.push(format!("equalizer@band{i}=f=31:t=o:w=1:g=0:mix=0:precision=f64"));
    }
    // Steady-state headroom covers tones, not arbitrary transient peaks. Keep the
    // output below full scale without FFmpeg's automatic make-up gain.
    chain.push("alimiter=limit=0.98:attack=2:release=40:level=0:latency=1".into());
    format!("@eq:lavfi=[{}],{LEVEL_FILTER}", chain.join(","))
}

fn frequency(i: usize, rate: i64) -> Option<i64> {
    ((CENTERS[i] as f64) < rate as f64 * 0.49).then_some(CENTERS[i])
}

// Adjacent peaking filters overlap; estimate the cascade response before the
// boost, as opposed to allowing the strongest single band to set all headroom.
fn headroom(bands: [i8; 10], rate: i64) -> i8 {
    if bands.iter().all(|&b| b <= 0) { return 0; }
    let rate = rate as f64;
    let mut filters = Vec::new();
    for (hz, gain) in CENTERS.into_iter().zip(bands) {
        if gain == 0 || hz as f64 >= rate * 0.49 { continue; }
        let angle = std::f64::consts::TAU * hz as f64 / rate;
        let sin = angle.sin();
        let alpha = sin * (std::f64::consts::LN_2 * 0.5 * angle / sin).sinh();
        let a = 10_f64.powf(gain as f64 / 40.);
        filters.push((angle.cos(), alpha * a, alpha / a));
    }
    let mut peak: f64 = 0.;
    for i in 0..=160 {
        let hz = 10. * ((rate * 0.49 / 10.).ln() * i as f64 / 160.).exp();
        let w = std::f64::consts::TAU * hz / rate;
        let (sin, cos) = w.sin_cos();
        let gain: f64 = filters.iter().map(|&(c, b, a)| {
            let x = (cos - c).powi(2);
            10. * ((x + (b * sin).powi(2)) / (x + (a * sin).powi(2))).log10()
        }).sum();
        if gain.is_finite() { peak = peak.max(gain); }
    }
    let strongest = bands.into_iter().max().unwrap_or(0).max(0);
    if bands == crate::BASS_PRESET { return 6.max((peak + 0.3).ceil() as i8); }
    strongest.max((peak + 0.3).ceil() as i8)
}

fn command(m: &Mpv, target: &str, name: &str, value: &str) -> Result<(), PlayerError> {
    m.command(&["af-command", "eq", name, value, target])
}
fn trim(m: &Mpv, db: i8) -> Result<(), PlayerError> {
    command(m, "volume@trim", "volume", &format!("-{}dB", db.max(0)))
}
fn band(m: &Mpv, i: usize, gain: i8, old: i8, hz: Option<i64>) -> Result<(), PlayerError> {
    let target = format!("equalizer@band{i}");
    if gain == 0 { command(m, &target, "mix", "0")?; }
    if let Some(hz) = hz { command(m, &target, "frequency", &hz.to_string())?; }
    command(m, &target, "gain", &gain.to_string())?;
    if gain != 0 && (old == 0 || hz.is_some()) { command(m, &target, "mix", "1")?; }
    Ok(())
}

/// One state per mpv instance, including the independent crossfade tail.
#[derive(Default)]
pub struct EqSlot {
    installed: bool,
    rate: i64,
    gains: [i8; 10],
    trim: i8,
}
impl EqSlot {
    pub fn apply(&mut self, m: &Mpv, bands: [i8; 10], reconfigured: bool) -> Result<(), PlayerError> {
        if !self.installed {
            if bands == [0; 10] { return Ok(()); }
            m.set_property_string("af", &graph())?;
            self.installed = true;
        }
        let Some(rate) = m.get_property_i64("audio-params/samplerate").filter(|&r| r >= 1000) else {
            self.rate = 0; // idle: desired values will apply on AUDIO_RECONFIG
            return Ok(());
        };
        let effective = std::array::from_fn(|i| if frequency(i, rate).is_some() { bands[i].clamp(-12, 12) } else { 0 });
        let new_trim = headroom(effective, rate);
        let full = reconfigured || self.rate != rate;
        let old_trim = self.trim;
        let old_gains = self.gains;
        self.rate = 0; // a partial/idle command failure cannot mark the instance up to date
        if full || new_trim > old_trim { trim(m, new_trim.max(old_trim))?; }
        for (i, &gain) in effective.iter().enumerate() {
            if full || gain != old_gains[i] {
                band(m, i, gain, old_gains[i], full.then(|| frequency(i, rate).unwrap_or(31)))?;
            }
        }
        if new_trim < old_trim { trim(m, new_trim)?; }
        self.trim = new_trim;
        self.gains = effective;
        self.rate = rate;
        Ok(())
    }

    pub fn remove_flat(&mut self, m: &Mpv) -> Result<(), PlayerError> {
        if self.installed {
            m.set_property_string("af", LEVEL_FILTER)?;
            *self = Self::default();
        }
        Ok(())
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    #[test]
    fn graph_is_named_neutral_and_safe_for_reconfiguration() {
        let g = graph();
        assert_eq!(g.matches("equalizer@band").count(), 10);
        assert_eq!(g.matches("f=31:t=o:w=1:g=0:mix=0").count(), 10);
        assert!(g.ends_with(LEVEL_FILTER));
        assert_eq!(frequency(0, 8000), Some(31));
        assert_eq!(frequency(7, 8000), None);
        assert_eq!(frequency(9, 32000), None);
        assert_eq!(frequency(9, 44100), Some(16000));
    }
    #[test]
    fn ramp_and_overlapping_headroom() {
        let target = [12; 10]; let mut now = [-12; 10];
        for i in 1..=12 { now = approach(now, target); assert_eq!(now, [-12 + i * 2; 10]); }
        assert_eq!(approach(now, target), target);
        assert_eq!(headroom([0; 10], 48000), 0);
        assert_eq!(headroom([-12; 10], 48000), 0);
        assert_eq!(headroom(crate::BASS_PRESET, 48000), 6);
        assert!(headroom([12,12,12,0,0,0,0,0,0,0], 48000) > 12);
    }
}
