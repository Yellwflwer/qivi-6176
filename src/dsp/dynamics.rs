use crate::dsp::comp_1176::{flush_denormal, Comp1176, FetParams};
use crate::dsp::comp_la2a::{CompLa2a, OptoParams};
use crate::params::DynRouting;

#[derive(Debug, Clone, Copy)]
pub struct DynamicsParams {
    pub dyn_mode: DynRouting,
    pub fet: FetParams,
    pub opto: OptoParams,
}

#[derive(Debug, Clone, Copy, Default)]
pub struct DynamicsOut {
    pub out0: f32,
    pub out1: f32,
    pub fet_gr_db: f32,
    pub fet_out0: f32,
    pub fet_out1: f32,
    pub opto_gr_db: f32,
    pub opto_out0: f32,
    pub opto_out1: f32,
}

/// Dual-compressor routing matrix (`Off`, `1176`, `LA-2A`, `1176 -> 2A`, `2A -> 1176`)
/// with clickless crossfading when switching modes.
#[derive(Debug, Clone)]
pub struct DynamicsSection {
    comp_1176: Comp1176,
    comp_la2a: CompLa2a,
    fet_mix: f64,
    opto_mix: f64,
    switch_alpha: f64,
    last_mode: DynRouting,
    order_fade: f64,
    order_alpha: f64,
    prev_out: [f32; 2],
}

impl Default for DynamicsSection {
    fn default() -> Self {
        let mut s = Self {
            comp_1176: Comp1176::default(),
            comp_la2a: CompLa2a::default(),
            fet_mix: 1.0,
            opto_mix: 1.0,
            switch_alpha: 0.01,
            last_mode: DynRouting::FetToOpto,
            order_fade: 1.0,
            order_alpha: 0.01,
            prev_out: [0.0; 2],
        };
        s.set_sample_rate(48_000.0);
        s
    }
}

impl DynamicsSection {
    pub fn set_sample_rate(&mut self, sample_rate: f64) {
        let sr = sample_rate.max(8_000.0);
        self.comp_1176.set_sample_rate(sr);
        self.comp_la2a.set_sample_rate(sr);
        // ~7 ms crossfade for clickless engage/bypass and mode swaps
        self.switch_alpha = 1.0 - (-1.0 / (0.007 * sr)).exp();
        self.order_alpha = 1.0 - (-1.0 / (0.006 * sr)).exp();
    }

    pub fn reset(&mut self) {
        self.comp_1176.reset();
        self.comp_la2a.reset();
        self.prev_out = [0.0; 2];
        self.order_fade = 1.0;
    }

    pub fn snap_mode(&mut self, mode: DynRouting) {
        self.last_mode = mode;
        self.fet_mix = match mode {
            DynRouting::FetOnly | DynRouting::FetToOpto | DynRouting::OptoToFet => 1.0,
            DynRouting::Off | DynRouting::OptoOnly => 0.0,
        };
        self.opto_mix = match mode {
            DynRouting::OptoOnly | DynRouting::FetToOpto | DynRouting::OptoToFet => 1.0,
            DynRouting::Off | DynRouting::FetOnly => 0.0,
        };
        self.order_fade = 1.0;
    }

    #[inline]
    fn update_mode_transitions(&mut self, mode: DynRouting) {
        if mode != self.last_mode {
            // When swapping serial order or switching compressors, briefly fade from prev_out
            // and reset newly engaged blocks so stale GR tails never click.
            let was_fet = matches!(
                self.last_mode,
                DynRouting::FetOnly | DynRouting::FetToOpto | DynRouting::OptoToFet
            );
            let was_opto = matches!(
                self.last_mode,
                DynRouting::OptoOnly | DynRouting::FetToOpto | DynRouting::OptoToFet
            );
            let is_fet = matches!(
                mode,
                DynRouting::FetOnly | DynRouting::FetToOpto | DynRouting::OptoToFet
            );
            let is_opto = matches!(
                mode,
                DynRouting::OptoOnly | DynRouting::FetToOpto | DynRouting::OptoToFet
            );

            if is_fet && !was_fet {
                self.comp_1176.reset();
            }
            if is_opto && !was_opto {
                self.comp_la2a.reset();
            }
            self.order_fade = 0.0;
            self.last_mode = mode;
        }

        let target_fet = match mode {
            DynRouting::FetOnly | DynRouting::FetToOpto | DynRouting::OptoToFet => 1.0,
            DynRouting::Off | DynRouting::OptoOnly => 0.0,
        };
        let target_opto = match mode {
            DynRouting::OptoOnly | DynRouting::FetToOpto | DynRouting::OptoToFet => 1.0,
            DynRouting::Off | DynRouting::FetOnly => 0.0,
        };

        self.fet_mix =
            flush_denormal(self.fet_mix + self.switch_alpha * (target_fet - self.fet_mix));
        self.opto_mix =
            flush_denormal(self.opto_mix + self.switch_alpha * (target_opto - self.opto_mix));
        self.order_fade =
            flush_denormal(self.order_fade + self.order_alpha * (1.0 - self.order_fade));
    }

    #[inline]
    pub fn process_stereo(
        &mut self,
        in0: f32,
        in1: f32,
        p: DynamicsParams,
        linked: bool,
    ) -> DynamicsOut {
        self.update_mode_transitions(p.dyn_mode);

        let mut res = match p.dyn_mode {
            DynRouting::Off => {
                if self.fet_mix < 1.0e-5 {
                    self.comp_1176.reset();
                }
                if self.opto_mix < 1.0e-5 {
                    self.comp_la2a.reset();
                }
                DynamicsOut {
                    out0: in0,
                    out1: in1,
                    fet_gr_db: 0.0,
                    fet_out0: 0.0,
                    fet_out1: 0.0,
                    opto_gr_db: 0.0,
                    opto_out0: 0.0,
                    opto_out1: 0.0,
                }
            }
            DynRouting::FetOnly => {
                if self.opto_mix < 1.0e-5 {
                    self.comp_la2a.reset();
                }
                let (f0, f1, f_gr) = self.comp_1176.process_stereo(in0, in1, p.fet, linked);
                let m = self.fet_mix as f32;
                let y0 = in0 + m * (f0 - in0);
                let y1 = in1 + m * (f1 - in1);
                DynamicsOut {
                    out0: y0,
                    out1: y1,
                    fet_gr_db: f_gr * m,
                    fet_out0: y0,
                    fet_out1: y1,
                    opto_gr_db: 0.0,
                    opto_out0: 0.0,
                    opto_out1: 0.0,
                }
            }
            DynRouting::OptoOnly => {
                if self.fet_mix < 1.0e-5 {
                    self.comp_1176.reset();
                }
                let (o0, o1, o_gr) = self.comp_la2a.process_stereo(in0, in1, p.opto, linked);
                let m = self.opto_mix as f32;
                let y0 = in0 + m * (o0 - in0);
                let y1 = in1 + m * (o1 - in1);
                DynamicsOut {
                    out0: y0,
                    out1: y1,
                    fet_gr_db: 0.0,
                    fet_out0: 0.0,
                    fet_out1: 0.0,
                    opto_gr_db: o_gr * m,
                    opto_out0: y0,
                    opto_out1: y1,
                }
            }
            DynRouting::FetToOpto => {
                let (f0, f1, f_gr) = self.comp_1176.process_stereo(in0, in1, p.fet, linked);
                let mf = self.fet_mix as f32;
                let mid0 = in0 + mf * (f0 - in0);
                let mid1 = in1 + mf * (f1 - in1);

                let (o0, o1, o_gr) = self.comp_la2a.process_stereo(mid0, mid1, p.opto, linked);
                let mo = self.opto_mix as f32;
                let y0 = mid0 + mo * (o0 - mid0);
                let y1 = mid1 + mo * (o1 - mid1);

                DynamicsOut {
                    out0: y0,
                    out1: y1,
                    fet_gr_db: f_gr * mf,
                    fet_out0: mid0,
                    fet_out1: mid1,
                    opto_gr_db: o_gr * mo,
                    opto_out0: y0,
                    opto_out1: y1,
                }
            }
            DynRouting::OptoToFet => {
                let (o0, o1, o_gr) = self.comp_la2a.process_stereo(in0, in1, p.opto, linked);
                let mo = self.opto_mix as f32;
                let mid0 = in0 + mo * (o0 - in0);
                let mid1 = in1 + mo * (o1 - in1);

                let (f0, f1, f_gr) = self.comp_1176.process_stereo(mid0, mid1, p.fet, linked);
                let mf = self.fet_mix as f32;
                let y0 = mid0 + mf * (f0 - mid0);
                let y1 = mid1 + mf * (f1 - mid1);

                DynamicsOut {
                    out0: y0,
                    out1: y1,
                    fet_gr_db: f_gr * mf,
                    fet_out0: y0,
                    fet_out1: y1,
                    opto_gr_db: o_gr * mo,
                    opto_out0: mid0,
                    opto_out1: mid1,
                }
            }
        };

        if self.order_fade < 0.9999 {
            let k = self.order_fade as f32;
            res.out0 = self.prev_out[0] + k * (res.out0 - self.prev_out[0]);
            res.out1 = self.prev_out[1] + k * (res.out1 - self.prev_out[1]);
        }
        self.prev_out = [res.out0, res.out1];
        res
    }

    /// Processes a single channel (0 = Mid, 1 = Side) in `MidOnly`/`SideOnly` modes.
    #[inline]
    pub fn process_mono(&mut self, ch: usize, input: f32, p: DynamicsParams) -> DynamicsOut {
        self.update_mode_transitions(p.dyn_mode);
        let ch = ch.min(1);

        let mut res = match p.dyn_mode {
            DynRouting::Off => {
                if self.fet_mix < 1.0e-5 {
                    self.comp_1176.reset();
                }
                if self.opto_mix < 1.0e-5 {
                    self.comp_la2a.reset();
                }
                DynamicsOut {
                    out0: input,
                    out1: input,
                    ..DynamicsOut::default()
                }
            }
            DynRouting::FetOnly => {
                if self.opto_mix < 1.0e-5 {
                    self.comp_la2a.reset();
                }
                let (f, f_gr) = self.comp_1176.process_mono(ch, input, p.fet);
                let m = self.fet_mix as f32;
                let y = input + m * (f - input);
                DynamicsOut {
                    out0: y,
                    out1: y,
                    fet_gr_db: f_gr * m,
                    fet_out0: y,
                    fet_out1: y,
                    opto_gr_db: 0.0,
                    opto_out0: 0.0,
                    opto_out1: 0.0,
                }
            }
            DynRouting::OptoOnly => {
                if self.fet_mix < 1.0e-5 {
                    self.comp_1176.reset();
                }
                let (o, o_gr) = self.comp_la2a.process_mono(ch, input, p.opto);
                let m = self.opto_mix as f32;
                let y = input + m * (o - input);
                DynamicsOut {
                    out0: y,
                    out1: y,
                    fet_gr_db: 0.0,
                    fet_out0: 0.0,
                    fet_out1: 0.0,
                    opto_gr_db: o_gr * m,
                    opto_out0: y,
                    opto_out1: y,
                }
            }
            DynRouting::FetToOpto => {
                let (f, f_gr) = self.comp_1176.process_mono(ch, input, p.fet);
                let mf = self.fet_mix as f32;
                let mid = input + mf * (f - input);

                let (o, o_gr) = self.comp_la2a.process_mono(ch, mid, p.opto);
                let mo = self.opto_mix as f32;
                let y = mid + mo * (o - mid);

                DynamicsOut {
                    out0: y,
                    out1: y,
                    fet_gr_db: f_gr * mf,
                    fet_out0: mid,
                    fet_out1: mid,
                    opto_gr_db: o_gr * mo,
                    opto_out0: y,
                    opto_out1: y,
                }
            }
            DynRouting::OptoToFet => {
                let (o, o_gr) = self.comp_la2a.process_mono(ch, input, p.opto);
                let mo = self.opto_mix as f32;
                let mid = input + mo * (o - input);

                let (f, f_gr) = self.comp_1176.process_mono(ch, mid, p.fet);
                let mf = self.fet_mix as f32;
                let y = mid + mf * (f - mid);

                DynamicsOut {
                    out0: y,
                    out1: y,
                    fet_gr_db: f_gr * mf,
                    fet_out0: y,
                    fet_out1: y,
                    opto_gr_db: o_gr * mo,
                    opto_out0: mid,
                    opto_out1: mid,
                }
            }
        };

        if self.order_fade < 0.9999 {
            let k = self.order_fade as f32;
            res.out0 = self.prev_out[0] + k * (res.out0 - self.prev_out[0]);
            res.out1 = res.out0;
        }
        self.prev_out = [res.out0, res.out1];
        res
    }
}
