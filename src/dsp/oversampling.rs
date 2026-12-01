use crate::params::OversamplingMode;

/// Fixed sub-block size at the base sample rate so oversampling never heap-allocates
/// regardless of DAW buffer size.
pub const OS_CHUNK_SIZE: usize = 64;
/// Maximum oversampling factor supported (8x in Auto/Offline mode).
pub const MAX_OS_FACTOR: usize = 8;
/// Maximum oversampled chunk length on the stack.
const MAX_OS_CHUNK_SAMPLES: usize = OS_CHUNK_SIZE * MAX_OS_FACTOR;
/// Power-of-two capacity for the pre-allocated phase-aligned dry delay ring buffer.
const DRY_DELAY_CAPACITY: usize = 64;
const DRY_DELAY_MASK: usize = DRY_DELAY_CAPACITY - 1;

/// Resolved concrete oversampling factor for the current processing mode.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum OversamplingFactor {
    X1 = 1,
    X2 = 2,
    X4 = 4,
    X8 = 8,
}

impl OversamplingFactor {
    #[inline]
    pub fn from_mode(mode: OversamplingMode, is_offline: bool) -> Self {
        match mode {
            OversamplingMode::X1 => Self::X1,
            OversamplingMode::X2 => Self::X2,
            OversamplingMode::X4 => Self::X4,
            OversamplingMode::Auto => {
                if is_offline {
                    Self::X8
                } else {
                    Self::X2
                }
            }
        }
    }

    #[inline]
    pub const fn as_usize(self) -> usize {
        self as usize
    }

    /// Integer-sample latency at the base sample rate matching the passband DC group
    /// delay of the cascaded HIIR half-band allpass polyphase stages:
    /// - 1x: 0 samples
    /// - 2x: Stage 1 roundtrip DC group delay = 3.9058 -> 4 samples
    /// - 4x: Stage 1 + Stage 2 / 2 = 3.9058 + 1.1040 = 5.0098 -> 5 samples
    /// - 8x: Stage 1 + Stage 2 / 2 + Stage 3 / 4 = 5.0098 + 0.5808 = 5.5906 -> 6 samples
    #[inline]
    pub const fn latency_samples(self) -> usize {
        match self {
            Self::X1 => 0,
            Self::X2 => 4,
            Self::X4 => 5,
            Self::X8 => 6,
        }
    }
}

/// Gazsi/HIIR elliptic half-band allpass coefficients (passband ripple < 1e-11, stopband > 116 dB).
/// Stage 1 (1x <-> 2x): 10 coefficients (5+5), transition BW = 0.04, stopband -124.1 dB.
const STAGE1_A0: [f64; 5] = [
    0.026_872_581_726_589_895,
    0.211_864_579_866_344_02,
    0.468_227_653_246_423_85,
    0.697_778_130_519_937_8,
    0.878_509_052_872_407_5,
];
const STAGE1_A1: [f64; 5] = [
    0.102_119_797_507_627_37,
    0.338_965_308_200_052_2,
    0.589_412_494_996_908_3,
    0.793_131_252_885_561,
    0.959_212_529_557_417_1,
];

/// Stage 2 (2x <-> 4x): 4 coefficients (2+2), transition BW = 0.25, stopband -116.8 dB.
const STAGE2_A0: [f64; 2] = [0.042_454_709_865_267_57, 0.393_319_893_190_326_23];
const STAGE2_A1: [f64; 2] = [0.170_739_850_497_498_62, 0.745_713_588_720_213_9];

/// Stage 3 (4x <-> 8x): 4 coefficients (2+2), transition BW = 0.35, stopband -159.7 dB.
const STAGE3_A0: [f64; 2] = [0.034_598_193_593_907_5, 0.352_835_051_897_479];
const STAGE3_A1: [f64; 2] = [0.144_533_046_656_578_73, 0.718_128_745_862_02];

#[inline]
fn flush_denormal(x: f64) -> f64 {
    if x.abs() < 1.0e-25 || !x.is_finite() {
        0.0
    } else {
        x
    }
}

/// First-order allpass section: H(z) = (a + z^-1) / (1 + a * z^-1)
#[derive(Debug, Clone, Copy, Default)]
struct Allpass1 {
    x1: f64,
    y1: f64,
}

impl Allpass1 {
    #[inline]
    fn reset(&mut self) {
        self.x1 = 0.0;
        self.y1 = 0.0;
    }

    #[inline]
    fn process(&mut self, input: f64, a: f64) -> f64 {
        let out = a * (input - self.y1) + self.x1;
        let out = flush_denormal(out);
        self.x1 = input;
        self.y1 = out;
        out
    }
}

/// Generic 2x polyphase half-band IIR stage with `N` allpass sections per branch.
#[derive(Debug, Clone)]
struct HalfBandStage<const N: usize> {
    up_a: [Allpass1; N],
    up_b: [Allpass1; N],
    down_a: [Allpass1; N],
    down_b: [Allpass1; N],
    a0: [f64; N],
    a1: [f64; N],
}

impl<const N: usize> HalfBandStage<N> {
    fn new(a0: [f64; N], a1: [f64; N]) -> Self {
        Self {
            up_a: [Allpass1::default(); N],
            up_b: [Allpass1::default(); N],
            down_a: [Allpass1::default(); N],
            down_b: [Allpass1::default(); N],
            a0,
            a1,
        }
    }

    fn reset(&mut self) {
        for s in &mut self.up_a {
            s.reset();
        }
        for s in &mut self.up_b {
            s.reset();
        }
        for s in &mut self.down_a {
            s.reset();
        }
        for s in &mut self.down_b {
            s.reset();
        }
    }

    /// Upsamples 1 sample into 2 samples `(even, odd)`.
    #[inline]
    fn upsample_sample(&mut self, x: f64) -> (f64, f64) {
        let mut even = x;
        let mut odd = x;
        for i in 0..N {
            even = self.up_a[i].process(even, self.a0[i]);
            odd = self.up_b[i].process(odd, self.a1[i]);
        }
        (even, odd)
    }

    /// Downsamples 2 samples `(even, odd)` into 1 sample.
    /// Using `0.5 * (A0(odd) + A1(even))` gives an exact allpass roundtrip `A0(z) * A1(z)`
    /// with 0.0 dB magnitude ripple and minimal latency.
    #[inline]
    fn downsample_sample(&mut self, even: f64, odd: f64) -> f64 {
        let mut path_a = odd;
        let mut path_b = even;
        for i in 0..N {
            path_a = self.down_a[i].process(path_a, self.a0[i]);
            path_b = self.down_b[i].process(path_b, self.a1[i]);
        }
        0.5 * (path_a + path_b)
    }
}

/// Single-channel 3-stage cascaded half-band IIR oversampler (1x, 2x, 4x, 8x).
#[derive(Debug, Clone)]
struct ChannelOversampler {
    stage1: HalfBandStage<5>,
    stage2: HalfBandStage<2>,
    stage3: HalfBandStage<2>,
}

impl ChannelOversampler {
    fn new() -> Self {
        Self {
            stage1: HalfBandStage::new(STAGE1_A0, STAGE1_A1),
            stage2: HalfBandStage::new(STAGE2_A0, STAGE2_A1),
            stage3: HalfBandStage::new(STAGE3_A0, STAGE3_A1),
        }
    }

    fn reset(&mut self) {
        self.stage1.reset();
        self.stage2.reset();
        self.stage3.reset();
    }

    /// Upsamples `input` (`len <= OS_CHUNK_SIZE`) into `out` (`len * factor`).
    fn upsample(&mut self, input: &[f32], out: &mut [f32], factor: OversamplingFactor) {
        let n = input.len();
        match factor {
            OversamplingFactor::X1 => {
                out[..n].copy_from_slice(input);
            }
            OversamplingFactor::X2 => {
                for (i, &x) in input.iter().enumerate() {
                    let (e, o) = self.stage1.upsample_sample(x as f64);
                    out[i * 2] = e as f32;
                    out[i * 2 + 1] = o as f32;
                }
            }
            OversamplingFactor::X4 => {
                for (i, &x) in input.iter().enumerate() {
                    let (e1, o1) = self.stage1.upsample_sample(x as f64);
                    let (e2_0, o2_0) = self.stage2.upsample_sample(e1);
                    let (e2_1, o2_1) = self.stage2.upsample_sample(o1);
                    let base = i * 4;
                    out[base] = e2_0 as f32;
                    out[base + 1] = o2_0 as f32;
                    out[base + 2] = e2_1 as f32;
                    out[base + 3] = o2_1 as f32;
                }
            }
            OversamplingFactor::X8 => {
                for (i, &x) in input.iter().enumerate() {
                    let (e1, o1) = self.stage1.upsample_sample(x as f64);
                    let (e2_0, o2_0) = self.stage2.upsample_sample(e1);
                    let (e2_1, o2_1) = self.stage2.upsample_sample(o1);
                    let (s0, s1) = self.stage3.upsample_sample(e2_0);
                    let (s2, s3) = self.stage3.upsample_sample(o2_0);
                    let (s4, s5) = self.stage3.upsample_sample(e2_1);
                    let (s6, s7) = self.stage3.upsample_sample(o2_1);
                    let base = i * 8;
                    out[base] = s0 as f32;
                    out[base + 1] = s1 as f32;
                    out[base + 2] = s2 as f32;
                    out[base + 3] = s3 as f32;
                    out[base + 4] = s4 as f32;
                    out[base + 5] = s5 as f32;
                    out[base + 6] = s6 as f32;
                    out[base + 7] = s7 as f32;
                }
            }
        }
    }

    /// Downsamples `os_in` (`out.len() * factor`) into `out`.
    fn downsample(&mut self, os_in: &[f32], out: &mut [f32], factor: OversamplingFactor) {
        match factor {
            OversamplingFactor::X1 => {
                out.copy_from_slice(&os_in[..out.len()]);
            }
            OversamplingFactor::X2 => {
                for (i, y) in out.iter_mut().enumerate() {
                    let d = self
                        .stage1
                        .downsample_sample(os_in[i * 2] as f64, os_in[i * 2 + 1] as f64);
                    *y = d as f32;
                }
            }
            OversamplingFactor::X4 => {
                for (i, y) in out.iter_mut().enumerate() {
                    let base = i * 4;
                    let d2_0 = self
                        .stage2
                        .downsample_sample(os_in[base] as f64, os_in[base + 1] as f64);
                    let d2_1 = self
                        .stage2
                        .downsample_sample(os_in[base + 2] as f64, os_in[base + 3] as f64);
                    *y = self.stage1.downsample_sample(d2_0, d2_1) as f32;
                }
            }
            OversamplingFactor::X8 => {
                for (i, y) in out.iter_mut().enumerate() {
                    let base = i * 8;
                    let d3_0 = self
                        .stage3
                        .downsample_sample(os_in[base] as f64, os_in[base + 1] as f64);
                    let d3_1 = self
                        .stage3
                        .downsample_sample(os_in[base + 2] as f64, os_in[base + 3] as f64);
                    let d3_2 = self
                        .stage3
                        .downsample_sample(os_in[base + 4] as f64, os_in[base + 5] as f64);
                    let d3_3 = self
                        .stage3
                        .downsample_sample(os_in[base + 6] as f64, os_in[base + 7] as f64);
                    let d2_0 = self.stage2.downsample_sample(d3_0, d3_1);
                    let d2_1 = self.stage2.downsample_sample(d3_2, d3_3);
                    *y = self.stage1.downsample_sample(d2_0, d2_1) as f32;
                }
            }
        }
    }
}

/// Fixed-capacity ring-buffer delay line for phase-aligning Dry or bypassed M/S channels
/// against the oversampled Wet branch latency. Zero heap allocations on the audio thread.
#[derive(Debug, Clone)]
pub struct DryDelayLine {
    buffer: [f32; DRY_DELAY_CAPACITY],
    write_pos: usize,
    delay_samples: usize,
}

impl Default for DryDelayLine {
    fn default() -> Self {
        Self::new()
    }
}

impl DryDelayLine {
    pub fn new() -> Self {
        Self {
            buffer: [0.0; DRY_DELAY_CAPACITY],
            write_pos: 0,
            delay_samples: 0,
        }
    }

    pub fn reset(&mut self) {
        self.buffer.fill(0.0);
        self.write_pos = 0;
    }

    #[inline]
    pub fn set_delay(&mut self, samples: usize) {
        let clamped = samples.min(DRY_DELAY_CAPACITY - 1);
        if clamped != self.delay_samples {
            self.delay_samples = clamped;
        }
    }

    #[inline]
    pub fn process_sample(&mut self, input: f32) -> f32 {
        if self.delay_samples == 0 {
            return input;
        }
        self.buffer[self.write_pos] = input;
        let read_pos = (self.write_pos + DRY_DELAY_CAPACITY - self.delay_samples) & DRY_DELAY_MASK;
        self.write_pos = (self.write_pos + 1) & DRY_DELAY_MASK;
        self.buffer[read_pos]
    }
}

/// Stereo half-band IIR oversampling engine operating on fixed stack-allocated chunks.
#[derive(Debug, Clone)]
pub struct StereoOversampler {
    ch: [ChannelOversampler; 2],
    current_factor: OversamplingFactor,
}

impl Default for StereoOversampler {
    fn default() -> Self {
        Self::new()
    }
}

impl StereoOversampler {
    pub fn new() -> Self {
        Self {
            ch: [ChannelOversampler::new(), ChannelOversampler::new()],
            current_factor: OversamplingFactor::X1,
        }
    }

    pub fn reset(&mut self) {
        self.ch[0].reset();
        self.ch[1].reset();
    }

    #[inline]
    pub fn current_factor(&self) -> OversamplingFactor {
        self.current_factor
    }

    /// Updates active oversampling factor; resets filter states if the factor changed.
    /// Returns `true` if the factor changed (caller should notify host latency & update sample rates).
    pub fn set_factor(&mut self, factor: OversamplingFactor) -> bool {
        if factor != self.current_factor {
            self.current_factor = factor;
            self.reset();
            true
        } else {
            false
        }
    }

    /// Processes a single base-rate chunk (`len <= OS_CHUNK_SIZE`) of two channels through
    /// the active oversampling factor using stack-allocated scratch buffers.
    pub fn process_chunk<F>(
        &mut self,
        ch0: &mut [f32],
        ch1: &mut [f32],
        mut process_os: F,
    ) where
        F: FnMut(&mut [f32], &mut [f32], usize),
    {
        let len = ch0.len().min(ch1.len()).min(OS_CHUNK_SIZE);
        if len == 0 {
            return;
        }

        let factor = self.current_factor;
        let f_usize = factor.as_usize();

        if factor == OversamplingFactor::X1 {
            process_os(&mut ch0[..len], &mut ch1[..len], 1);
            return;
        }

        let os_len = len * f_usize;
        let mut os_buf0 = [0.0_f32; MAX_OS_CHUNK_SAMPLES];
        let mut os_buf1 = [0.0_f32; MAX_OS_CHUNK_SAMPLES];

        self.ch[0].upsample(&ch0[..len], &mut os_buf0[..os_len], factor);
        self.ch[1].upsample(&ch1[..len], &mut os_buf1[..os_len], factor);

        process_os(&mut os_buf0[..os_len], &mut os_buf1[..os_len], f_usize);

        self.ch[0].downsample(&os_buf0[..os_len], &mut ch0[..len], factor);
        self.ch[1].downsample(&os_buf1[..os_len], &mut ch1[..len], factor);
    }

    /// Processes a single channel chunk (`len <= OS_CHUNK_SIZE`) for `MidOnly`/`SideOnly`
    /// where only one channel enters the oversampled analog path.
    pub fn process_mono_chunk<F>(&mut self, channel_idx: usize, buf: &mut [f32], mut process_os: F)
    where
        F: FnMut(&mut [f32], usize),
    {
        let len = buf.len().min(OS_CHUNK_SIZE);
        if len == 0 {
            return;
        }

        let ch_idx = channel_idx.min(1);
        let factor = self.current_factor;
        let f_usize = factor.as_usize();

        if factor == OversamplingFactor::X1 {
            process_os(&mut buf[..len], 1);
            return;
        }

        let os_len = len * f_usize;
        let mut os_buf = [0.0_f32; MAX_OS_CHUNK_SAMPLES];

        self.ch[ch_idx].upsample(&buf[..len], &mut os_buf[..os_len], factor);
        process_os(&mut os_buf[..os_len], f_usize);
        self.ch[ch_idx].downsample(&os_buf[..os_len], &mut buf[..len], factor);
    }
}
