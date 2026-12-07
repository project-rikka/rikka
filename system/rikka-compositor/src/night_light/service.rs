use rikka_seam::{Call, EventInfo, Manifest, Method, MethodInfo, Service};
use rikka_session::night_light::{CAPABILITY, CHANGED, STATE, VERSION};

use crate::state::Compositor;

#[derive(Debug)]
pub(crate) struct NightLightService;

impl Service<Compositor> for NightLightService {
    fn manifest(&self) -> Manifest {
        Manifest::new(CAPABILITY, VERSION)
            .summary("Night light")
            .method(MethodInfo::new(STATE).summary(
                "The colour temperature now, tonight's span and the displays that cannot warm",
            ))
            .event(
                EventInfo::new(CHANGED)
                    .summary("The night light warmed, cooled or changed its plan")
                    .latest(),
            )
    }

    fn call(&mut self, compositor: &mut Compositor, method: Method, call: Call) {
        match &*method {
            STATE => compositor.night_light.status.answer(call),
            _ => call.unknown_method(),
        }
    }
}
