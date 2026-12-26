use crate::vehicle::Controls;

/// How the steering position arrives. Each kind of device needs its own shaping.
#[derive(Clone, Copy, Debug, PartialEq)]
pub enum Steering {
    /// Keyboard: -1, 0 or 1.
    Keys(f32),
    /// Gamepad stick from -1 to 1.
    Stick(f32),
    /// USB wheel from -1 to 1 of its range, used as it is.
    Wheel(f32),
}

/// Raw state of the controls. Pedals run from 0 to 1.
#[derive(Clone, Copy, Debug, PartialEq)]
pub struct DriverInput {
    pub steering: Steering,
    pub throttle: f32,
    pub brake: f32,
    /// Pedals come from keys, so press them gradually.
    pub digital_pedals: bool,
    pub handbrake: bool,
    /// True only on the step where the button went down.
    pub shift_up: bool,
    pub shift_down: bool,
}

impl Default for DriverInput {
    fn default() -> Self {
        Self {
            steering: Steering::Keys(0.0),
            throttle: 0.0,
            brake: 0.0,
            digital_pedals: true,
            handbrake: false,
            shift_up: false,
            shift_down: false,
        }
    }
}

/// Turns raw input into smooth controls.
#[derive(Clone, Copy, Debug, Default)]
pub struct ControlFilter {
    steer: f32,
    throttle: f32,
    brake: f32,
}

const DEAD_ZONE: f32 = 0.08;
/// Keys and sticks ask for at most this sideways acceleration, in m/s2.
const COMFORT_ACCELERATION: f32 = 5.5;

impl ControlFilter {
    /// Share of the steering range that keys and sticks may use at a speed.
    fn steer_range(speed: f32, wheelbase: f32, max_angle: f32) -> f32 {
        // Angle for the comfort limit, with an allowance for understeer.
        let curvature = COMFORT_ACCELERATION / (speed * speed).max(1.0);
        ((wheelbase * curvature).atan() * 1.35 / max_angle).clamp(0.02, 1.0)
    }

    pub fn update(
        &mut self,
        input: &DriverInput,
        speed: f32,
        wheelbase: f32,
        max_steer: f32,
        dt: f32,
    ) -> Controls {
        let speed = speed.abs();
        let range = Self::steer_range(speed, wheelbase, max_steer);
        match input.steering {
            Steering::Keys(v) => {
                let target = v.clamp(-1.0, 1.0) * range;
                let returning = target.abs() < self.steer.abs() || target * self.steer < 0.0;
                // Seconds from centre to the full allowed angle, and back.
                let time = if returning {
                    0.35
                } else {
                    0.55 + (speed / 60.0).min(0.4)
                };
                let step = range / time * dt;
                self.steer += (target - self.steer).clamp(-step, step);
            }
            Steering::Stick(v) => {
                let size = ((v.abs() - DEAD_ZONE) / (1.0 - DEAD_ZONE)).clamp(0.0, 1.0);
                let target = size.powf(1.6).copysign(v) * range;
                self.steer += (target - self.steer) * (dt / 0.09).min(1.0);
            }
            Steering::Wheel(v) => self.steer = v.clamp(-1.0, 1.0),
        }
        let (press, release) = if input.digital_pedals {
            (1.8 * dt, 5.0 * dt)
        } else {
            (1.0, 1.0)
        };
        let pedal = |now: f32, target: f32, press: f32| {
            now + (target.clamp(0.0, 1.0) - now).clamp(-release, press)
        };
        self.throttle = pedal(self.throttle, input.throttle, press);
        self.brake = pedal(self.brake, input.brake, press * 1.4);
        Controls {
            steer: self.steer,
            throttle: self.throttle,
            brake: self.brake,
            handbrake: if input.handbrake { 1.0 } else { 0.0 },
            shift_up: input.shift_up,
            shift_down: input.shift_down,
        }
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    const DT: f32 = 1.0 / 120.0;

    fn hold(filter: &mut ControlFilter, steering: Steering, speed: f32, seconds: f32) -> f32 {
        let input = DriverInput {
            steering,
            ..DriverInput::default()
        };
        let mut steer = 0.0;
        for _ in 0..(seconds / DT) as usize {
            let before = filter.steer;
            steer = filter.update(&input, speed, 2.75, 0.61, DT).steer;
            if matches!(steering, Steering::Keys(_)) {
                assert!((steer - before).abs() < 0.03, "keyboard steering jumped");
            }
        }
        steer
    }

    #[test]
    fn keyboard_steering_is_gradual_and_returns_to_centre() {
        let mut f = ControlFilter::default();
        assert!(hold(&mut f, Steering::Keys(1.0), 0.0, 0.1) < 0.3);
        assert_eq!(hold(&mut f, Steering::Keys(1.0), 0.0, 1.0), 1.0);
        assert_eq!(hold(&mut f, Steering::Keys(0.0), 0.0, 1.0), 0.0);
    }

    #[test]
    fn keyboard_steering_shrinks_with_speed_but_a_wheel_does_not() {
        let fast = hold(
            &mut ControlFilter::default(),
            Steering::Keys(-1.0),
            28.0,
            3.0,
        );
        assert!((-0.08..-0.01).contains(&fast), "{fast}");
        let wheel = hold(
            &mut ControlFilter::default(),
            Steering::Wheel(-0.5),
            28.0,
            0.1,
        );
        assert_eq!(wheel, -0.5);
    }

    #[test]
    fn stick_noise_is_ignored() {
        assert_eq!(
            hold(
                &mut ControlFilter::default(),
                Steering::Stick(0.05),
                10.0,
                1.0
            ),
            0.0
        );
    }
}
