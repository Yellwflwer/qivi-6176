---
name: hardware-vst-ui
description: >-
  Guides the visual design, custom vector controls, ballistic VU metering,
  compact GR history / I-O metering panel, and lock-free Audio-to-UI telemetry
  for the QIVI 6176 VST3 plugin editor. Use when building, styling, or updating
  the plugin GUI, custom SVG rotary knobs, meters, routing controls, or
  real-time visualization state.
---

# Hardware-Inspired Analog VST3 UI Guidelines

Use these principles whenever building or refining the plugin editor (e.g., `nih_plug_vizia`, `nih_plug_egui`, or custom vector/SVG canvas).

## 1. Visual Direction: Clean, Minimalist, Sharp Analog Hardware

- **Hardware Faceplate Identity**:
  - Emulate a precision rackmount channel strip faceplate inspired by classic 6176 hardware: anodized dark charcoal/slate brushed aluminum panels, crisp silk-screened off-white/silver legends, fine hairline dividers, subtle recessed bezels, and warm amber/cream backlit meter glass.
  - Use clear visual zoning for the 3 reorderable blocks (**610-B Pre/EQ**, **1176LN**, **LA-2A**) plus a compact top/bottom utility bar (Block Order selector, Dual-Comp Serial/Parallel routing, M/S / Dual Mono / Stereo Linked switch, Sidechain HPF/Tilt, Oversampling, Calibration Headroom, Auto-Gain, Global Mix).
- **Avoid Generic Web/SaaS Aesthetics**:
  - Do **not** use bubbly web cards, generic CSS/Tailwind gradients, oversized drop shadows, neon glow spam, low-contrast pastel pills, or blurry raster sprites.
  - Favor crisp vector geometry, 1px physical hairlines, restrained tactile contrast, and legible tabular numerals (`font-variant-numeric: tabular-nums`) so numeric readouts never jitter.
- **High-DPI & Font Consistency**:
  - Render controls via resolution-independent vector paths / SVG so the UI stays razor-sharp at 100%, 150%, and 200% scaling.
  - Embed all UI fonts directly in the binary (`include_bytes!`) so Windows and macOS render identically without falling back to mismatched OS fonts.

## 2. Custom Controls & Hardware Metering

### Custom SVG Rotary Knobs
- Design authentic hardware knob variants (e.g., fluted Bakelite for 610-B/LA-2A, skirted/knurled pointer knobs for 1176LN, compact stepped switches for EQ frequencies and ratios) with crisp tick marks and indicator pointers.
- Required interaction ergonomics:
  - Vertical drag to adjust value (standard DAW feel).
  - `Shift` + drag (or right-click/Ctrl modifier) for fine-grained adjustment.
  - Double-click to reset to default parameter value.
  - Mouse wheel support with hover focus.
  - Clear value tooltip/readout on hover or active drag without shifting layout.

### Analog VU Meter with True Ballistics
- Implement a custom vector analog VU meter with standard ANSI/IEC VU ballistics:
  - ~`300 ms` integration / rise time to 99% of `0 VU`, with realistic slight underdamped overshoot (~`1–1.5%`) and smooth return damping modeled via a 2nd-order critically/slightly-underdamped spring-damper integrator on the UI frame tick (or decimated envelope).
  - Warm backlit meter scale (`-20` to `+3 VU`, red zone above `0 VU`), calibrated to the active **Calibration Headroom** reference (`0 VU`).
  - Switchable display sources: `IN`, `OUT`, `GR 1176`, `GR LA-2A`, or `TOTAL GR`.

### Compact GR History & I/O Metering Strip
- Include a clean, compact dedicated monitoring zone (kept intentionally understated so it complements rather than overpowers the hardware faceplate):
  - **GR History Trace**: Scrolling real-time gain-reduction graph with subtle dB gridlines and distinct, restrained trace colors (e.g., amber/gold for 1176 FET GR and cool cyan/ivory for LA-2A Opto GR).
  - **I/O Peak & RMS Bar Meters**: Crisp stereo (or M/S) segmented LED/bar Input and Output meters with peak-hold markers and red clip indicators (click to clear).

## 3. Lock-Free Audio Thread -> UI Thread Communication

Never share locks (`Mutex`, `RwLock`) between `Plugin::process` and the editor.

- **Instantaneous Metering (`Atomics`)**:
  - Share an `Arc<MeterState>` containing `AtomicF32` / `AtomicU32` fields (e.g., `input_peak_l/r`, `output_peak_l/r`, `input_rms`, `output_rms`, `gr_1176_db`, `gr_la2a_db`, `clip_flags`).
  - Audio thread stores/updates peaks using `Ordering::Relaxed` (or atomic max/exchange); UI thread reads and applies display decay at 60 fps.
- **GR History Stream (Lock-Free SPSC Ring Buffer)**:
  - Use a pre-allocated lock-free SPSC ring buffer (e.g., `rtrb` or `triple_buffer`) to push decimated GR history frames from the audio thread at a steady rate (~`60–120 Hz`, e.g., accumulating peak GR over `sample_rate / 60` samples and pushing one compact `GrFrame { gr_1176: f32, gr_la2a: f32 }`).
  - If the UI is closed or momentarily behind and the ring buffer is full, **silently drop** the frame on the audio thread—never block or allocate.
  - On each UI repaint, drain all available frames into the UI-owned circular history buffer.
- **UI -> Audio Parameter Updates**:
  - Always route user control changes through `nih-plug`'s `ParamSetter` (`begin_set_parameter`, `set_parameter`, `end_set_parameter`) so DAW automation recording, touch/latch modes, and undo/redo work seamlessly.

## 4. UI Verification Checklist

1. Confirm zero `Mutex`/`RwLock` usage in any struct touched by `Plugin::process`.
2. Test knob drag, `Shift` fine-tune, double-click reset, and automation playback while audio is streaming.
3. Verify VU needle ballistics settle smoothly at 60 fps without jitter or excessive CPU usage.
4. Check layout sharpness and text alignment across 100% and 200% HiDPI scaling on both Windows and macOS.
