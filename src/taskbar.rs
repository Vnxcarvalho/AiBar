//! Descobre onde estão os botões da barra de tarefas, para os cartões não cobri-los.
use crate::{app, layout::Span, native};
use std::{sync::{Mutex, OnceLock}, thread::{self, Thread}, time::Duration};
use windows::{core::Result, Win32::{System::Com::*, UI::{Accessibility::*, WindowsAndMessaging::IsWindowVisible}}};

#[derive(Clone, Default, PartialEq)]
pub struct Buttons { pub icons: Vec<Span>, pub others: Vec<Span> }

static NOW: Mutex<Buttons> = Mutex::new(Buttons { icons: vec![], others: vec![] });
static WATCHER: OnceLock<Thread> = OnceLock::new();
/// Depois de uma troca de janela, mede algumas vezes enquanto os ícones se animam.
const BURST: [u64; 4] = [120, 250, 500, 700];

pub fn now() -> Buttons { NOW.lock().unwrap().clone() }

/// Avisa que uma janela abriu, fechou ou trocou de foco.
pub fn nudge() { if let Some(t) = WATCHER.get() { t.unpark(); } }

pub fn watch() {
    let t = thread::Builder::new().stack_size(256 * 1024).spawn(|| {
        unsafe { let _ = CoInitializeEx(None, COINIT_MULTITHREADED); }
        let mut finder = None;
        loop {
            measure(&mut finder);
            let before = std::time::Instant::now();
            thread::park_timeout(Duration::from_secs(10));
            if before.elapsed() < Duration::from_secs(10) {
                for ms in BURST { thread::sleep(Duration::from_millis(ms)); measure(&mut finder); }
            }
        }
    });
    if let Ok(t) = t { let _ = WATCHER.set(t.thread().clone()); }
}

fn measure(finder: &mut Option<Finder>) {
    // Em caso de erro o Explorer pode estar reiniciando: mantém a última medida.
    let Ok(found) = read(finder) else { *finder = None; return };
    let mut now = NOW.lock().unwrap();
    if *now == found { return; }
    *now = found;
    drop(now);
    app::refresh();
}

/// Consulta pronta, reaproveitada entre as medições.
struct Finder { uia: IUIAutomation, is_button: IUIAutomationCondition, cache: IUIAutomationCacheRequest }

impl Finder {
    fn new() -> Result<Self> {
        unsafe {
            let uia: IUIAutomation = CoCreateInstance(&CUIAutomation, None, CLSCTX_INPROC_SERVER)?;
            let is_button = uia.CreatePropertyCondition(UIA_ControlTypePropertyId, &UIA_ButtonControlTypeId.0.into())?;
            let cache = uia.CreateCacheRequest()?;
            cache.AddProperty(UIA_BoundingRectanglePropertyId)?;
            cache.AddProperty(UIA_AutomationIdPropertyId)?;
            Ok(Self { uia, is_button, cache })
        }
    }
}

fn read(finder: &mut Option<Finder>) -> Result<Buttons> {
    let mut out = Buttons::default();
    let Some(bar) = native::taskbar_window().filter(|h| unsafe { IsWindowVisible(*h) }.as_bool()) else { return Ok(out) };
    if finder.is_none() { *finder = Some(Finder::new()?); }
    let f = finder.as_ref().unwrap();
    unsafe {
        let all = f.uia.ElementFromHandle(bar)?.FindAllBuildCache(TreeScope_Descendants, &f.is_button, &f.cache)?;
        for i in 0..all.Length()? {
            let e = all.GetElement(i)?;
            let r = e.CachedBoundingRectangle()?;
            if r.right <= r.left { continue; }
            let weather = e.CachedAutomationId().is_ok_and(|id| id == "WidgetsButton");
            if weather { &mut out.others } else { &mut out.icons }.push(Span { left: r.left, right: r.right });
        }
    }
    Ok(out)
}
