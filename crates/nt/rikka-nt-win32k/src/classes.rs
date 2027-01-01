use rikka_nt_kernel::subsystem::process_id;

use crate::heap::Heap;
use crate::layout::class;
use crate::worlds::Worlds;

#[derive(Clone, Debug, Default)]
pub(crate) struct Class {
    pub(crate) atom: u16,
    pub(crate) base_atom: u16,
    pub(crate) name: Vec<u8>,
    pub(crate) process: u32,
    pub(crate) style: u32,
    pub(crate) function: u16,
    pub(crate) is_ansi: bool,
    pub(crate) procedure: u64,
    pub(crate) class_extra: u32,
    pub(crate) window_extra: u32,
    pub(crate) instance: u64,
    pub(crate) icon: u64,
    pub(crate) small_icon: u64,
    pub(crate) cursor: u64,
    pub(crate) background: u64,
    pub(crate) menu: MenuName,
    pub(crate) at: usize,
    pub(crate) windows: u32,
    pub(crate) context: u32,
}

#[derive(Clone, Copy, Debug, Default)]
pub(crate) struct MenuName {
    pub(crate) ansi: u64,
    pub(crate) wide: u64,
    pub(crate) name: u64,
}

#[derive(Debug, Default)]
pub(crate) struct Classes {
    all: Vec<Option<Class>>,
}

#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub(crate) struct ClassId(usize);

impl Class {
    fn name_at(&self) -> usize {
        self.at + class::LEN + self.class_extra as usize
    }

    fn len(&self) -> usize {
        class::LEN + self.class_extra as usize + self.name.len()
    }

    pub(crate) fn publish(&self, desktop: &Worlds) {
        let put_word = |offset: usize, value: u64| desktop.put(self.at + offset, value);
        let put_half = |offset: usize, value: u32| desktop.put(self.at + offset, value);
        desktop.put(self.at + class::ATOM, self.base_atom);
        desktop.put(self.at + class::FUNCTION, self.function);
        let flags = if self.is_ansi { class::IS_ANSI } else { 0 };
        desktop.put(self.at + class::FLAGS, flags);
        put_half(class::STYLE, self.style);
        put_half(class::CLASS_EXTRA, self.class_extra);
        put_word(class::MENU_ANSI, self.menu.ansi);
        put_word(class::MENU_WIDE, self.menu.wide);
        put_word(class::PROCEDURE, self.procedure);
        put_word(class::MENU_NAME, self.menu.name);
        put_word(class::NAME, self.name_at() as u64);
        for (at, byte) in (self.name_at()..).zip(&self.name) {
            desktop.put(at, *byte);
        }
        put_word(class::SMALL_ICON, self.small_icon);
        put_word(class::INSTANCE, self.instance);
        put_word(class::BACKGROUND, self.background);
        put_half(class::WINDOW_EXTRA, self.window_extra);
    }
}

impl Classes {
    pub(crate) fn find(&self, atom: u16, instance: u64) -> Option<ClassId> {
        let process = process_id();
        let named = |class: &Class| {
            (class.process == process || class.process == 0)
                && (class.atom == atom || class.base_atom == atom)
        };
        let position = |wanted: &dyn Fn(&Class) -> bool| {
            self.all
                .iter()
                .position(|class| class.as_ref().is_some_and(wanted))
        };
        position(&|class| named(class) && class.instance == instance)
            .or_else(|| position(&|class| named(class) && class.style & class::GLOBAL_STYLE != 0))
            .or_else(|| position(&|class| named(class)))
            .map(ClassId)
    }

    pub(crate) fn is_registered(&self, atom: u16, instance: u64) -> bool {
        let process = process_id();
        self.all.iter().flatten().any(|class| {
            class.process == process && class.atom == atom && class.instance == instance
        })
    }

    pub(crate) fn forget_process(&mut self, heap: &mut Heap, process: u32) {
        for slot in &mut self.all {
            if let Some(class) = slot.take_if(|class| class.process == process) {
                heap.free(class.at);
            }
        }
    }

    pub(crate) fn insert(
        &mut self,
        desktop: &Worlds,
        heap: &mut Heap,
        mut class: Class,
    ) -> Option<ClassId> {
        let len = class.len();
        class.at = heap.allocate(len)?;
        desktop.clear(class.at, len);
        class.publish(desktop);
        let free = self.all.iter().position(Option::is_none);
        let index = free.unwrap_or_else(|| {
            self.all.push(None);
            self.all.len() - 1
        });
        self.all[index] = Some(class);
        Some(ClassId(index))
    }

    pub(crate) fn remove(&mut self, heap: &mut Heap, id: ClassId) {
        if let Some(class) = self.all[id.0].take() {
            heap.free(class.at);
        }
    }

    pub(crate) fn keeps(&self, context: u32) -> bool {
        self.all
            .iter()
            .flatten()
            .any(|class| class.context == context)
    }

    pub(crate) fn get(&self, id: ClassId) -> Option<&Class> {
        self.all.get(id.0)?.as_ref()
    }

    pub(crate) fn get_mut(&mut self, id: ClassId) -> Option<&mut Class> {
        self.all.get_mut(id.0)?.as_mut()
    }
}
