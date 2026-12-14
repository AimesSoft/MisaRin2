//! GTK 4 only copies non-position axes to GdkTimeCoord when the event has
//! a GdkDeviceTool. Preserve XI2 pressure for the GTK drag history in the
//! other case. GTK remains responsible for routing, grabs and coordinates.
use std::collections::{HashMap, VecDeque};
use std::ffi::c_void;
use x11_dl::{xinput2 as xi, xlib};

#[derive(Clone, Copy)]
struct Axis {
    number: i32,
    min: f64,
    max: f64,
}

impl Axis {
    fn pressure(self, mask: &[u8], values: &[f64]) -> Option<f64> {
        let i = self.number;
        if i < 0 || i as usize >= mask.len() * 8 || !xi::XIMaskIsSet(mask, i) {
            return None;
        }
        // XI2 packs values for the set bits only. Scroll/tilt axes can be
        // absent from a motion even though the device advertises them.
        let index = (0..i).filter(|&n| xi::XIMaskIsSet(mask, n)).count();
        let value = (values.get(index)? - self.min) / (self.max - self.min);
        value.is_finite().then(|| value.clamp(0.0, 1.0))
    }
}

struct Sample {
    time: u32,
    x: f64,
    y: f64,
    pressure: f64,
    press: bool,
}

pub struct PressureHistory {
    x: xlib::Xlib,
    xi: xi::XInput2,
    opcode: Option<i32>,
    axes: Option<HashMap<i32, Axis>>,
    samples: VecDeque<Sample>,
}

impl PressureHistory {
    pub fn open() -> Option<Self> {
        Some(Self {
            x: xlib::Xlib::open().ok()?,
            xi: xi::XInput2::open().ok()?,
            opcode: None,
            axes: None,
            samples: VecDeque::new(),
        })
    }

    /// # Safety
    /// `ptr` must be the XEvent borrowed from the same GdkX11Display's
    /// ::xevent signal. GDK owns the cookie and has called XGetEventData.
    pub unsafe fn observe(&mut self, ptr: *mut c_void) {
        let Some(event) = (unsafe { ptr.cast::<xlib::XEvent>().as_ref() }) else {
            return;
        };
        if unsafe { event.type_ } != xlib::GenericEvent {
            return;
        }
        let cookie = unsafe { &event.generic_event_cookie };
        let display = cookie.display;
        let opcode = self.opcode.get_or_insert_with(|| {
            let (mut code, mut first, mut error) = (0, 0, 0);
            unsafe {
                (self.x.XQueryExtension)(
                    display,
                    c"XInputExtension".as_ptr(),
                    &mut code,
                    &mut first,
                    &mut error,
                );
            }
            code
        });
        if *opcode == 0 || cookie.extension != *opcode {
            return;
        }
        if matches!(
            cookie.evtype,
            xi::XI_HierarchyChanged | xi::XI_DeviceChanged
        ) {
            self.axes = None;
            return;
        }
        let press = cookie.evtype == xi::XI_ButtonPress;
        if (!press && cookie.evtype != xi::XI_Motion) || cookie.data.is_null() {
            return;
        }
        // The extension opcode and event type above identify XIDeviceEvent.
        let input = unsafe { &*cookie.data.cast::<xi::XIDeviceEvent>() };
        if input.flags & xi::XIPointerEmulated != 0 {
            return;
        }
        let b = &input.buttons;
        if press {
            if input.detail != 1 {
                return;
            }
        } else if b.mask_len <= 0 || b.mask.is_null() || unsafe { *b.mask } & 2 == 0 {
            return;
        }
        let v = &input.valuators;
        if v.mask_len <= 0 || v.mask.is_null() || v.values.is_null() {
            return;
        }
        if self.axes.is_none() {
            self.axes = Some(unsafe { self.pressure_axes(display) });
        }
        let Some(axis) = self
            .axes
            .as_ref()
            .and_then(|axes| axes.get(&input.sourceid))
        else {
            return;
        };
        // Xlib provides one double per set bit for the lifetime of this event.
        let mask = unsafe { std::slice::from_raw_parts(v.mask, v.mask_len as usize) };
        let count = mask.iter().map(|b| b.count_ones() as usize).sum();
        let values = unsafe { std::slice::from_raw_parts(v.values, count) };
        if let Some(pressure) = axis.pressure(mask, values) {
            // Limit retained history even for drags outside the canvas.
            if self.samples.len() >= 1024 {
                self.samples.pop_front();
            }
            self.samples.push_back(Sample {
                time: input.time as u32,
                x: input.event_x,
                y: input.event_y,
                pressure,
                press,
            });
        }
    }

    // Query all attached devices together, so hot-unplugging an individual
    // pen between the event and the query cannot issue an invalid device ID.
    unsafe fn pressure_axes(&self, display: *mut xlib::Display) -> HashMap<i32, Axis> {
        let mut axes = HashMap::new();
        let mut count = 0;
        // SAFETY: the signal's display remains valid; XIQueryDevice owns the
        // device and class arrays until the matching XIFreeDeviceInfo.
        unsafe {
            let label = (self.x.XInternAtom)(display, c"Abs Pressure".as_ptr(), 1);
            if label == 0 {
                return axes;
            }
            let devices = (self.xi.XIQueryDevice)(display, xi::XIAllDevices, &mut count);
            if devices.is_null() {
                return axes;
            }
            for i in 0..count {
                let dev = &*devices.add(i as usize);
                for j in 0..dev.num_classes {
                    let class = *dev.classes.add(j as usize);
                    if (*class)._type != xi::XIValuatorClass {
                        continue;
                    }
                    let a = &*class.cast::<xi::XIValuatorClassInfo>();
                    if a.label == label && a.max > a.min {
                        axes.insert(
                            dev.deviceid,
                            Axis {
                                number: a.number,
                                min: a.min,
                                max: a.max,
                            },
                        );
                    }
                }
            }
            (self.xi.XIFreeDeviceInfo)(devices);
        }
        axes
    }

    /// Match the GDK surface position as well as the timestamp. Several
    /// samples can share a millisecond, especially during fast strokes.
    pub fn take(&mut self, time: u32, x: f64, y: f64, press: bool) -> Option<f64> {
        while self
            .samples
            .front()
            .is_some_and(|p| (time.wrapping_sub(p.time) as i32) > 0)
        {
            self.samples.pop_front();
        }
        let index = self
            .samples
            .iter()
            .take_while(|p| p.time == time)
            .position(|p| p.press == press && (p.x - x).abs() < 0.01 && (p.y - y).abs() < 0.01)?;
        self.samples.remove(index).map(|p| p.pressure)
    }
}

#[test]
fn sparse_valuators_use_the_advertised_number_and_range() {
    let axis = Axis {
        number: 4,
        min: 100.0,
        max: 1100.0,
    };
    assert_eq!(axis.pressure(&[0b10011], &[4., 6., 500.]), Some(0.4));
    assert_eq!(axis.pressure(&[0b10000], &[100.]), Some(0.0));
    assert_eq!(axis.pressure(&[0b11], &[4., 6.]), None);
    assert_eq!(axis.pressure(&[0b10000], &[f64::NAN]), None);
}
