//! Cyber Universe OS kernel entry point.

#![no_std]
#![no_main]
#![feature(abi_x86_interrupt)]

extern crate alloc;

mod acpi;
mod acasa; // P6-TUF-81: where your data lives, the guest mode
mod block;
mod cadere;
mod arch;
mod boot;
mod drivers;
mod fs;
mod gfx;
mod hw;
mod input;
mod log;
mod mem;
mod net;
mod modmgr;
mod pci;
mod power;
mod proc;
mod sched;
mod seif;
mod servicii; // P6-TUF-40: the start-up manager
mod planificate; // P6-TUF-64: the scheduled tasks
mod shell;
mod syscall;
mod term;
#[cfg(feature = "qemu-test")]
mod qemu;
mod random;
mod pornire;
mod revenire;
mod versiune;
#[cfg(feature = "qemu-test")]
mod tests;
mod time;
mod ui;

use arch::x86_64::halt_forever;

/// Kernel version shown at boot.
pub const VERSION: &str = env!("CARGO_PKG_VERSION");

/// Size of the kernel's own boot stack (Limine's stack is in bootloader memory, which is reclaimed).
const BOOT_STACK_SIZE: usize = 128 * 1024;

#[repr(C, align(16))]
struct BootStack([u8; BOOT_STACK_SIZE]);

static mut BOOT_STACK: BootStack = BootStack([0; BOOT_STACK_SIZE]);

/// Kernel entry point, called by Limine in 64-bit long mode. Moves to the kernel's own stack at once.
#[unsafe(no_mangle)]
extern "C" fn kmain() -> ! {
    // SAFETY: BOOT_STACK is used only from here on, as the stack of `kernel_main`, which never returns;
    // its top is 16-byte aligned, so after `call` the stack has the alignment the System V ABI expects.
    unsafe {
        core::arch::asm!(
            "mov rsp, {top}",
            "xor ebp, ebp",
            "call {main}",
            top = in(reg) (core::ptr::addr_of_mut!(BOOT_STACK) as *mut u8).add(BOOT_STACK_SIZE),
            main = sym kernel_main,
            options(noreturn)
        )
    }
}

extern "C" fn kernel_main() -> ! {
    time::mark_boot();
    drivers::serial::init();

    if !boot::BASE_REVISION.is_supported() {
        serial_println!("EROARE: revizia protocolului Limine nu e suportata");
        halt_forever();
    }

    serial_println!("CYBER UNIVERSE OS: BOOT OK");

    if gfx::console::init() {
        gfx::console::set_color(gfx::console::ACCENT);
        println!("Cyber Universe OS");
        gfx::console::set_color(gfx::console::FOREGROUND);
        println!("versiune nucleu {}", VERSION);
        println!();
        serial_println!("ECRAN OK");
    } else {
        serial_println!("AVERTISMENT: niciun ecran utilizabil");
    }

    info!("jurnal: pornit (nucleu {})", VERSION);

    arch::x86_64::init();
    info!(
        "cpu: GDT si IDT incarcate (CS={:#04x}, TR={:#04x})",
        arch::x86_64::gdt::current_cs(),
        arch::x86_64::gdt::current_tr()
    );

    if !mem::init() {
        error!("mem: nucleul nu poate gestiona memoria, opresc");
        panic!("initializarea memoriei a esuat");
    }
    arch::x86_64::smp::reserve_trampoline(); // before low memory is handed out (K6-02)
    // P6-29: a RAM copy of the screen, so scrolling never reads video memory (slow on real graphics cards).
    if gfx::console::enable_shadow() {
        info!("ecran: copie in memorie a ecranului pornita (derularea nu mai citeste memoria placii video)");
    }
    #[cfg(feature = "test-high-dma")]
    test_high_dma();
    sched::init();

    let has_acpi = acpi::init();
    // P6-85 (C-116): the computer's model from SMBIOS (read only; independent of ACPI).
    hw::smbios::init();
    if has_acpi {
        acpi::fadt::init();
    }
    if has_acpi && acpi::madt::init() && arch::x86_64::apic::init() {
        time::start();
        if drivers::keyboard::init() {
            drivers::mouse::init();
        }
        // Test builds that run everything (drivers, file systems, self-tests) on every processor (K6-02b).
        #[cfg(feature = "test-smp-all")]
        arch::x86_64::smp::start_all();
    } else {
        warn!("sistem: fara ceas (APIC indisponibil); continui fara intreruperi");
    }
    if has_acpi {
        pci::init();
    }
    match drivers::rtc::now() {
        Some(t) => info!("rtc: {:04}-{:02}-{:02} {:02}:{:02}:{:02}", t.year, t.month, t.day, t.hour, t.minute, t.second),
        None => warn!("rtc: ceasul calculatorului nu raspunde"),
    }
    boot::collect_files();
    fs::init();
    if time::uptime_ms().is_some() {
        drivers::usb::init(); // needs the clock (waits for USB 3 links)
    }
    // A real disk (NVMe first, then SATA) gives /disk, unless the test disk image already did; P6-100: a partition marked
    // cyber.rw wins, and every disk goes into the disk inventory.
    let nvme = drivers::nvme::init().map(|d| ("nvme", alloc::boxed::Box::new(d) as alloc::boxed::Box<dyn block::BlockDevice>));
    let sata = drivers::ahci::init().map(|d| ("sata", alloc::boxed::Box::new(d) as alloc::boxed::Box<dyn block::BlockDevice>));
    // P6-TUF-54: the device manager shows which controller each disk driver took (both use the first one).
    if nvme.is_some() {
        if let Some(d) = pci::find(0x01, 0x08, 0x02) {
            d.claim("nvme");
        }
    }
    if sata.is_some() {
        if let Some(d) = pci::find(0x01, 0x06, 0x01) {
            d.claim("ahci");
        }
    }
    fs::mount_own([nvme, sata].into_iter().flatten().collect(), "/disk");
    drivers::nic::init_global();
    net::init();
    let sticks: alloc::vec::Vec<_> =
        drivers::usb::take_disks().into_iter().map(|s| alloc::boxed::Box::new(s) as alloc::boxed::Box<dyn block::BlockDevice>).collect();
    // P6-551: started from the own disk, that partition is /usb and a stick is only read, at /usb2.
    if fs::mount_boot(&sticks, "/usb") {
        fs::mount_rescue(sticks, "/usb2");
    } else if !sticks.is_empty() {
        fs::mount_best(sticks, "/usb");
    }
    versiune::record_at_boot("/usb"); // P6-TUF-07: the version this boot runs (a later update asks for a restart)
    drivers::hda::init_boot(); // P6-TUF-24: after /usb (never during a board test); real hardware: only on command
    apply_settings();
    acasa::publish(); // P6-TUF-81: home = the stick, else the own disk with cyber.rw, else memory
    // Every Limine response has been read (memory map, HHDM, framebuffer, RSDP, modules): its memory can be reused.
    mem::reclaim_bootloader();

    report_boot_metrics();

    #[cfg(feature = "qemu-test")]
    run_tests();

    #[cfg(not(feature = "qemu-test"))]
    {
        // P6-TUF-81: in the guest mode nothing that writes or sends runs at start-up (only the desktop and the shell).
        let guest = acasa::guest();
        // P6-102: the boot switch first (`o-data` / `garda` put Windows as the next boot before anything can hang).
        if !guest {
            // P6-463 (C-200): the emergency stop through the hub listens from every boot in the OS, before the list.
            shell::urgenta::start_at_boot();
            pornire::at_boot("/usb");
            // P6-50: a new version on trial is confirmed later; one that never confirmed is replaced by the old one.
            if revenire::at_boot("/usb") == revenire::Outcome::Returned {
                power::reboot(None);
            }
            if revenire::auto_update("/usb") {
                power::reboot(None); // `/usb/actualizare-automata`: a new version was put in place
            }
            // P6-770 (C-221 (C)): the Claude bridge before the list, the resumed job and the resumed live session: each of
            // them holds this thread until its end (a night of training), so after them the bridge never started.
            start_bridge_at_boot();
            // P6-130 (C-159 step 3): a live session that asked for the restart (`actualizeaza`) goes on here.
            let resumed_from_list = shell::live::resume_if_asked();
            shell::lucrare::resume_if_present(); // P6-140: a long job cut off (power, hang) goes on from its next step
            shell::auto::run_if_present(); // P6-41: `/usb/auto/teste.txt` = the automatic test loop (restarts at the end)
            if resumed_from_list {
                power::reboot(None); // the session came from the list: back to Windows, as at the list's end
            }
            revenire::system_ready();
        }
        // P6-TUF-40: each of these can be turned off in Setari > Pornire (`pornire_<nume> = "oprit"`).
        if !guest && servicii::enabled("actualizari") {
            revenire::start_background_check(); // P6-TUF-25 step 2: security fixes by themselves, never while busy
        }
        if !guest {
            pornire::system_ready();
            shell::panou::start_at_boot(); // P6-TUF-03: only the QEMU OS on TUF has `hub/panou-la-pornire`
            if servicii::enabled("consola") {
                net::remote::start_if_asked(); // P6-49: `remote.porneste` next to the key = the remote console at boot
            }
            net::telecomanda_releu::start_at_boot(); // P6-492: `telecomanda.releu` on the stick = the remote screen's relay
            if servicii::enabled("hub") {
                shell::hubcmd::start_if_asked(); // P6-64: `/usb/hub/la-pornire` = run Adrian's commands from the hub
            }
            if servicii::enabled("copii") {
                shell::copii::start_schedule(); // P6-TUF-41 step 2: the scheduled backups (only with the copies' key)
            }
            planificate::start(); // P6-TUF-64: Adrian's scheduled tasks (planificate.txt; nothing in it = nothing runs)
            hw::istoric::start(60_000); // P6-TUF-46: temperature and memory, one sample a minute, the last 24 h
            // P6-TUF-47: the health report once the network had its chance (DHCP: at most 15 s); the panel's sender sends it.
            sched::spawn_system(|| {
                let deadline = time::uptime_ms().unwrap_or(0) + 15_000;
                while !net::ready() && net::config().is_some() && time::uptime_ms().unwrap_or(0) < deadline {
                    sched::sleep_ms(250);
                }
                shell::sanatate::at_boot();
            });
        }
        let off: alloc::vec::Vec<&str> = servicii::names().into_iter().filter(|n| !servicii::enabled(n)).collect();
        if !off.is_empty() {
            info!("pornire: oprite din Setari > Pornire: {}", off.join(", "));
        }
        if servicii::enabled("desktop") {
            run_desktop(&["desktop", "pornire"]); // the desktop first; when it closes (Escape), the text shell
        }
        loop {
            shell::run();
        }
    }
}

/// Starts the desktop if there is a screen and a `/bin/desktop`, and waits until it closes. Returns
/// whether it ran. P6-TUF-34: a real start passes `pornire` (the first-start steps when there are no settings yet).
fn run_desktop(args: &[&str]) -> bool {
    if ui::screen_size().is_none() {
        return false;
    }
    match proc::spawn_path("/bin/desktop", args) {
        Ok(id) => {
            proc::wait(id);
            true
        }
        Err(e) => {
            warn!("desktop: nu porneste ({})", e.message());
            false
        }
    }
}

/// P6-577 / P6-770: the Claude bridge at boot (`punte.cheie` + `telecomanda.releu`, not turned off in Setari > Pornire), started
/// before anything that holds the boot thread (the automatic list, a resumed job); the bridge's own guards keep it to reading,
/// `coada-opreste` and `opreste-urgent` while they run. The test `auto-punte` calls the same function before its list.
#[cfg_attr(all(feature = "qemu-test", not(feature = "test-auto-punte")), allow(dead_code))]
fn start_bridge_at_boot() -> bool {
    servicii::enabled("punte") && net::punte::start_at_boot()
}

/// Settings saved by the Settings app that the kernel applies at start-up (the keyboard layout).
fn apply_settings() {
    // P6-61: the stick's settings first (they travel with it), then the disk's.
    let Some((path, text)) = ["/usb/config/settings.toml", "/disk/config/settings.toml"]
        .into_iter()
        .find_map(|p| fs::read_all(p).ok().map(|t| (p, t)))
    else {
        return;
    };
    let text = alloc::string::String::from_utf8_lossy(&text);
    let ro = text.lines().any(|l| l.split_once('=').is_some_and(|(k, v)| k.trim() == "tastatura" && v.trim() == "\"ro\""));
    if ro {
        drivers::keyboard::set_layout(drivers::keyboard::Layout::Ro);
        info!("tastatura: aranjament romanesc (din setari, {})", path);
    }
    // P6-TUF-55: the network settings (`retea = "fix"` with `retea_ip`, `retea_masca`, `retea_ruta`, `retea_dns`;
    // with DHCP, `retea_dns` alone picks the name server). A broken fixed setting is ignored: DHCP stays.
    if net::config().is_some() {
        let value = |key: &str| {
            text.lines()
                .filter_map(|l| l.split_once('='))
                .find(|(k, _)| k.trim() == key)
                .map(|(_, v)| alloc::string::String::from(v.trim().trim_matches('"')))
        };
        let ip = |key: &str| value(key).and_then(|v| net::parse_ip(&v));
        if value("retea").as_deref() == Some("fix") {
            match (ip("retea_ip"), ip("retea_masca"), ip("retea_ruta").or(Some([0; 4])), ip("retea_dns").or(Some([0; 4]))) {
                (Some(ip), Some(mask), Some(gateway), Some(dns)) => {
                    net::set_mode(net::Mode::Fixed { ip, mask, gateway, dns });
                    info!("retea: adresa fixa din setari ({})", path);
                }
                _ => warn!("retea: setarile de adresa fixa din {} sunt incomplete; raman pe DHCP", path),
            }
        } else if let Some(dns) = ip("retea_dns") {
            net::set_mode(net::Mode::Dhcp { dns: Some(dns) });
            info!("retea: DNS ales de mana din setari ({})", path);
        }
    }
    // P6-TUF-56: lock the screen after `blocare_dupa` idle minutes (needs a vault; 0 or nothing = never).
    if let Some(m) = text.lines().filter_map(|l| l.split_once('=')).find(|(k, _)| k.trim() == "blocare_dupa").and_then(|(_, v)| v.trim().trim_matches('"').parse::<u64>().ok()) {
        ui::set_idle_lock_minutes(m);
        if m > 0 {
            info!("blocare: ecranul se blocheaza dupa {} min fara folosire (din setari)", m);
        }
    }
    // P6-TUF-48: the frames' theme (`tema = "luminos"`; dark otherwise).
    if text.lines().any(|l| l.split_once('=').is_some_and(|(k, v)| k.trim() == "tema" && v.trim() == "\"luminos\"")) {
        ui::server::set_light(true);
        info!("tema: luminoasa (din setari, {})", path);
    }
}

/// Logs how long the kernel took to start and how much memory it uses (read by tools/metrics.sh).
fn report_boot_metrics() {
    unsafe extern "C" {
        static __kernel_start: u8;
        static __kernel_end: u8;
    }
    // Only the addresses of the linker symbols are taken, never their contents.
    let image = core::ptr::addr_of!(__kernel_end) as u64 - core::ptr::addr_of!(__kernel_start) as u64;
    let used = mem::frame::used_frames() * mem::map::PAGE_SIZE;
    let (heap_used, heap_mapped) = mem::heap::stats();
    let boot = match time::since_boot_us() {
        Some(us) => alloc::format!("{}.{:03} ms", us / 1000, us % 1000),
        None => alloc::string::String::from("necunoscut"),
    };
    info!(
        "metrici: pornire {}; memorie nucleu {} KiB (imagine {} KiB + cadre {} KiB, heap {} / {} KiB); libera {} MiB",
        boot,
        (image + used) / 1024,
        image / 1024,
        used / 1024,
        heap_used / 1024,
        heap_mapped / 1024,
        mem::frame::free_frames() * mem::map::PAGE_SIZE / (1024 * 1024)
    );
}

/// Self-tests compiled only into test builds; each scenario in tests/scenarios.txt checks their output.
#[cfg(feature = "qemu-test")]
fn run_tests() -> ! {
    warn!("jurnal: test avertisment");
    error!("jurnal: test eroare");

    // Breakpoint: the kernel must log it and continue.
    // SAFETY: int3 only raises #BP, whose handler returns.
    unsafe { core::arch::asm!("int3") }
    info!("test: dupa breakpoint, nucleul continua");

    test_frames();
    // With -m 6G (test-high-dma) touching every frame would take minutes under emulation.
    // P6-596: the same with RAM above 4 GiB in any test build (`kronos-gpu-stare-ram-sus`, -m 3G: well over 10 minutes).
    #[cfg(not(any(feature = "test-high-dma", feature = "test-ram-513")))]
    if mem::frame::top_of_ram() <= 1 << 32 {
        test_all_frames();
    } else {
        info!("test: cadrele libere nescrise una cate una (RAM peste 4 GiB: ar tine minute in emulare)");
    }
    test_paging();
    test_gpu_decode();
    shell::raport_self_test();
    shell::compara::self_test();
    shell::coada::self_test();
    drivers::gpu_i14::ckpt_513_start_self_test(); // P6-554
    drivers::gpu_i14::ckpt_513_guard_self_test(); // P6-599 (K2 / K5)
    drivers::gpu_i14::zeroed_self_test(); // P6-609 (Z7-3)
    shell::urgenta::self_test(); // P6-463 (C-200)
    ui::clip::self_test(); // P6-462
    proc::rights::self_test();
    assert!(acpi::fadt::self_test(), "acpi: FADT RESET_REG decodat gresit");
    info!("test: FADT RESET_REG decodare OK");
    hw::smbios::self_test();
    hw::temp::self_test();
    hw::tco::pure_test(); // P6-351 step 6
    hw::paznic_nucleu::pure_test(); // P6-429
    hw::uhl::self_test();
    drivers::wifi::self_test();
    assert!(hw::names::self_test(), "hw: tabelul de nume hardware gresit");
    info!("test: tabelul de nume hardware OK (Wi-Fi recunoscut dupa clasa si id)");
    if let Err(e) = net::sntp::self_test() {
        panic!("sntp: verificarea interna a esuat: {}", e);
    }
    info!("test: ora din retea: datele si ora de vara OK");
    test_heap();
    test_timer();
    test_threads();
    test_preemption();
    test_sleep_and_mutex();
    test_address_spaces();
    test_user_mode();
    test_files();
    test_canvas();
    #[cfg(feature = "test-net")]
    test_network();
    #[cfg(feature = "test-dns")]
    test_dns();
    #[cfg(feature = "test-tcp")]
    test_tcp();
    #[cfg(feature = "test-remote")]
    test_remote();
    #[cfg(feature = "test-telecomanda")]
    test_telecomanda();
    #[cfg(feature = "test-telecomanda-cec3")]
    test_telecomanda_cec3();
    #[cfg(feature = "test-telecomanda-intrari")]
    test_telecomanda_intrari();
    #[cfg(feature = "test-telecomanda-schimb")]
    test_telecomanda_schimb();
    #[cfg(feature = "test-telecomanda-reporneste")]
    {
        assert!(net::wait_ready(5000), "test: DHCP nu a dat nicio adresa");
        net::telecomanda::start(net::telecomanda::PORT_DEFAULT).expect("test: telecomanda nu a pornit");
        sched::sleep_ms(90_000); // the client restarts the machine meanwhile
        panic!("test: clientul nu a repornit calculatorul");
    }
    #[cfg(feature = "test-telecomanda-releu")]
    test_telecomanda_releu();
    #[cfg(feature = "test-punte")]
    test_punte();
    #[cfg(feature = "test-punte-tine")]
    test_punte_tine();
    #[cfg(feature = "test-punte-putere")]
    test_punte_putere();
    #[cfg(feature = "test-telecomanda-fereastra")]
    net::telecomanda::window_self_test();
    #[cfg(feature = "test-ram-513")]
    drivers::gpu_i14::ram_513_self_test(); // P6-498
    #[cfg(feature = "test-raport-lung")]
    {
        gfx::console::self_test_any_block(); // P6-506
        drivers::gpu_i6::long_report_self_test();
        drivers::gpu_i6::console_turns_self_test();
    }
    #[cfg(feature = "test-ecran-antrenare")]
    gfx::ecran_sarcina::self_test();
    #[cfg(feature = "test-appnet")]
    test_appnet();
    #[cfg(feature = "test-crypto")]
    test_crypto();
    #[cfg(feature = "test-https")]
    test_https();
    #[cfg(feature = "test-https-real")]
    test_https_real();
    #[cfg(feature = "test-https-nucleu")]
    {
        assert!(net::wait_ready(5000), "test: DHCP nu a dat nicio adresa");
        add_test_root();
        net::tls_link::self_test();
    }
    #[cfg(feature = "test-web")]
    test_web();
    #[cfg(feature = "test-claude")]
    test_claude();
    #[cfg(feature = "test-claude-app")]
    test_claude_app();
    #[cfg(feature = "test-claude-tools")]
    test_claude_tools();
    #[cfg(feature = "test-agent")]
    test_agent();
    #[cfg(feature = "test-update")]
    test_update();
    #[cfg(feature = "test-magazin")]
    test_magazin();
    #[cfg(feature = "test-servicii")]
    test_services();
    #[cfg(feature = "test-aplicatii")]
    shell::panou::self_test_apps(); // P6-TUF-43
    #[cfg(feature = "test-sanatate")]
    test_health(); // P6-TUF-47
    #[cfg(all(feature = "test-copii", not(feature = "test-copii-tuf")))]
    test_copies(); // P6-TUF-41
    #[cfg(feature = "test-copii-tuf")]
    test_copies_tuf(); // P6-TUF-41 step 3
    #[cfg(feature = "test-kronos-fereastra")]
    test_kronos_window(); // P6-TUF-44
    #[cfg(feature = "test-editor-fisiere")]
    test_editor_files(); // P6-TUF-45
    #[cfg(feature = "test-istoric")]
    test_history(); // P6-TUF-46
    #[cfg(feature = "test-teme")]
    test_themes(); // P6-TUF-48
    #[cfg(feature = "test-diacritice")]
    test_diacritics(); // P6-TUF-49
    #[cfg(feature = "test-f1")]
    test_f1_help(); // P6-TUF-50
    #[cfg(feature = "test-tabele")]
    test_tables(); // P6-TUF-52
    #[cfg(feature = "test-documente")]
    test_documents(); // P6-TUF-53
    #[cfg(feature = "test-documente-suita")]
    test_documents_suite();
    #[cfg(feature = "test-documente-word")]
    test_documents_word(); // P6-TUF-121
    #[cfg(feature = "test-foi")]
    test_sheets_round_trip(); // P6-TUF-122
    #[cfg(feature = "test-navigator")]
    test_navigator(); // P6-TUF-51
    #[cfg(feature = "test-navigator-stil")]
    test_navigator_style(); // P6-TUF-90
    #[cfg(feature = "test-navigator-public")]
    test_navigator_public(); // P6-TUF-90
    #[cfg(feature = "test-navigator-n1")]
    test_navigator_n1(); // P6-TUF-92
    #[cfg(feature = "test-navigator-n2")]
    test_navigator_n2(); // P6-TUF-93
    #[cfg(feature = "test-dispozitive")]
    test_devices(); // P6-TUF-54
    #[cfg(feature = "test-retea-setari")]
    test_network_settings(); // P6-TUF-55
    #[cfg(feature = "test-blocare")]
    test_lock_screen(); // P6-TUF-56
    #[cfg(feature = "test-prezentare")]
    test_slideshow(); // P6-TUF-57
    #[cfg(feature = "test-diapozitive")]
    test_slides_pptx();
    #[cfg(feature = "test-email")]
    test_email(); // P6-TUF-97
    #[cfg(feature = "test-email-fereastra")]
    test_email_window(); // P6-TUF-98
    #[cfg(feature = "test-email-dosare")]
    test_email_folders(); // P6-TUF-99
    #[cfg(feature = "test-email-noi")]
    test_email_new(); // P6-TUF-101
    #[cfg(feature = "test-email-mutare")]
    test_email_move(); // P6-TUF-102
    #[cfg(feature = "test-email-necitite")]
    test_email_unread(); // P6-TUF-103
    #[cfg(feature = "test-email-redirectionare")]
    test_email_forward(); // P6-TUF-104
    #[cfg(feature = "test-email-conturi")]
    test_email_accounts(); // P6-TUF-105
    #[cfg(feature = "test-email-agenda")]
    test_email_book(); // P6-TUF-106
    #[cfg(feature = "test-email-ciorne")]
    test_email_drafts(); // P6-TUF-107
    #[cfg(feature = "test-email-semnatura")]
    test_email_signature(); // P6-TUF-108
    #[cfg(feature = "test-email-ciorne-cont")]
    test_email_drafts_kept(); // P6-532
    #[cfg(feature = "test-email-stea")]
    test_email_star(); // P6-TUF-109
    #[cfg(feature = "test-email-filtru")]
    test_email_filter(); // P6-TUF-110
    #[cfg(feature = "test-email-alese")]
    test_email_chosen(); // P6-TUF-111
    #[cfg(feature = "test-email-alese-refuz")]
    test_email_chosen_refused(); // P6-538
    #[cfg(feature = "test-email-fisiere")]
    test_email_files(); // P6-TUF-112
    #[cfg(feature = "test-email-fisiere-capcane")]
    test_email_files_traps(); // P6-540
    #[cfg(feature = "test-email-deschide")]
    test_email_open(); // P6-TUF-113
    #[cfg(feature = "test-email-deschide-capcane")]
    test_email_open_traps(); // P6-541
    #[cfg(feature = "test-email-clic-capcane")]
    test_email_click_traps(); // P6-544
    #[cfg(feature = "test-email-agrafa")]
    test_email_clip(); // P6-547
    #[cfg(feature = "test-email-proba")]
    test_email_check(); // P6-585
    #[cfg(feature = "test-foto")]
    test_photo_editor(); // P6-TUF-59
    #[cfg(feature = "test-agenda")]
    test_agenda(); // P6-TUF-60
    #[cfg(feature = "test-inregistrare")]
    test_recording(); // P6-TUF-61
    #[cfg(feature = "test-diferente")]
    test_compare(); // P6-TUF-63
    #[cfg(feature = "test-planificate")]
    test_scheduled(); // P6-TUF-64
    #[cfg(feature = "test-git")]
    test_git(); // P6-TUF-62
    #[cfg(feature = "test-git-retea")]
    test_git_network(); // PLAN-OS 4.1, P6-468
    #[cfg(feature = "test-claude-git")]
    test_claude_git(); // PLAN-OS 4.4, P6-469
    #[cfg(feature = "test-kronos-rezumat")]
    test_summary(); // P6-TUF-65
    #[cfg(feature = "test-stres")]
    test_stress();
    #[cfg(feature = "test-drepturi")]
    test_app_rights();
    #[cfg(feature = "test-seif")]
    test_vault();
    #[cfg(feature = "test-ajutor")]
    test_help();
    #[cfg(feature = "test-prima-pornire")]
    test_first_start();
    #[cfg(feature = "test-profil")]
    test_profile();
    #[cfg(feature = "test-revenire")]
    revenire::self_test();
    #[cfg(feature = "test-revenire")]
    pornire::self_test();
    #[cfg(feature = "test-tco")]
    hw::tco::self_test();
    #[cfg(feature = "test-tco-viu")]
    shell::live::guard_test(); // P6-133
    #[cfg(feature = "test-paznic-proba")]
    hw::tco::probe_test(); // P6-351 step 6
    #[cfg(feature = "test-paznic-nucleu")]
    hw::paznic_nucleu::self_test(); // P6-429
    #[cfg(feature = "test-ghpush")]
    test_ghpush();
    #[cfg(feature = "test-urgenta")]
    test_urgenta(); // P6-463 (C-200)
    #[cfg(feature = "test-sinc")]
    shell::sinc::self_test(); // P6-TUF-35
    #[cfg(feature = "test-panou")]
    shell::panou::self_test(); // P6-TUF-01 step 3
    #[cfg(feature = "test-usb")]
    assert!(boot::medium() == boot::Medium::Disk, "test: pornit de pe {:?}, nu de pe stick", boot::medium());
    #[cfg(feature = "test-usb")]
    info!("{}", pornire::status("/usb")); // P6-102: the stick's limine.conf, as built, has both entries
    #[cfg(feature = "test-pornire-ssd")]
    test_own_boot();
    #[cfg(feature = "test-instaleaza")]
    shell::instaleaza::self_test();
    #[cfg(any(feature = "test-disk", feature = "test-ahci", feature = "test-nvme"))]
    test_disk_files("/disk");
    #[cfg(feature = "test-usbdisk")]
    {
        test_disk_files("/usb");
        // P6-29: the same checks with 64 KiB per READ(10) (`usb citire mare`), then back to 4 KiB.
        crate::drivers::usb::storage::set_big_reads(true);
        test_disk_files("/usb");
        crate::drivers::usb::storage::set_big_reads(false);
        info!("test: usb: citire 64 KiB pe comanda OK, inapoi la 4 KiB");
        crate::drivers::usb::storage::self_test_csw_verdict();
        info!("test: usb: restul din CSW la READ(10) / WRITE(10) = eroare, la celelalte comenzi nu (RO85-1) OK");
    }
    #[cfg(feature = "test-disk")]
    test_fat32_mbr();
    test_elf();
    test_user_files();
    test_dma_guard();

    #[cfg(feature = "test-keyboard")]
    test_keyboard();

    #[cfg(feature = "test-keyboard-ro")]
    test_keyboard_romanian();

    #[cfg(feature = "test-mouse")]
    test_mouse();

    #[cfg(feature = "test-usb-hotplug")]
    test_usb_hotplug();

    #[cfg(feature = "test-windows")]
    test_windows();

    #[cfg(feature = "test-appwindow")]
    test_appwindow();

    #[cfg(feature = "test-desktop")]
    test_desktop();

    #[cfg(feature = "test-fatwrite")]
    test_fat_write();

    #[cfg(feature = "test-fat-mare")]
    test_fat_mare();

    #[cfg(feature = "test-disc-propriu")]
    test_own_disk();

    #[cfg(feature = "test-modules")]
    test_modules();

    #[cfg(feature = "test-sysapps")]
    test_system_apps();

    #[cfg(feature = "test-files-usb")]
    test_files_usb();

    #[cfg(feature = "test-jurnale")]
    test_log_viewer();

    #[cfg(feature = "test-despre")]
    test_about();

    #[cfg(feature = "test-repornire")]
    test_restart_needed();

    #[cfg(feature = "test-revenire-aleasa")]
    test_swap_with_old();

    #[cfg(feature = "test-files2")]
    test_files_comfort();

    #[cfg(feature = "test-monitor")]
    test_monitor_graphs();
    #[cfg(feature = "test-cadere")]
    test_crash_report();

    #[cfg(feature = "test-lansator")]
    test_launcher();

    #[cfg(feature = "test-setari")]
    test_settings_search();

    #[cfg(feature = "test-harta")]
    test_disk_map();

    #[cfg(feature = "test-imagini")]
    test_image_viewer();

    #[cfg(feature = "test-arhive")]
    test_archives();

    #[cfg(feature = "test-calculator")]
    test_calculator();

    #[cfg(feature = "test-captura")]
    test_screenshot();

    #[cfg(feature = "test-notite")]
    test_notes();

    #[cfg(feature = "test-editor2")]
    test_editor_tabs();

    #[cfg(feature = "test-editor-cod")]
    test_editor_code();

    #[cfg(feature = "test-editor-anulare")]
    test_editor_undo();

    #[cfg(feature = "test-terminal2")]
    test_terminal_tabs();

    #[cfg(feature = "test-ceas")]
    test_clock();

    #[cfg(feature = "test-pdf")]
    test_pdf();
    #[cfg(feature = "test-pdf-adnotari")]
    test_pdf_annotations();

    #[cfg(feature = "test-sunet")]
    test_sound();

    #[cfg(feature = "test-player")]
    test_player();

    #[cfg(feature = "test-video")]
    test_video();

    #[cfg(feature = "test-discuri")]
    test_disks();

    #[cfg(feature = "test-pregatire")]
    test_prepare_disk();

    #[cfg(feature = "test-pregatire-sata")]
    test_prepare_sata();

    #[cfg(feature = "test-pregatire-semnat")]
    test_prepare_signed();

    #[cfg(feature = "test-confidentialitate")]
    test_privacy();

    #[cfg(feature = "test-putere")]
    test_power();

    #[cfg(feature = "test-cautare-globala")]
    test_global_search();

    #[cfg(feature = "test-setari-mutare")]
    test_settings_move();

    #[cfg(feature = "test-musafir")]
    test_guest();

    #[cfg(feature = "test-descarca")]
    test_download();

    #[cfg(feature = "test-fs-seek")]
    test_fs_seek();

    #[cfg(feature = "test-kgb")]
    test_kgb();

    #[cfg(feature = "test-std")]
    test_std();
    #[cfg(feature = "test-std-fire")]
    test_std_fire();
    #[cfg(feature = "test-kgb-std")]
    test_kgb_std();
    #[cfg(feature = "test-calc-std")]
    test_calc_std();
    #[cfg(feature = "test-pdf-std")]
    test_pdf_std();
    #[cfg(feature = "test-office-std")]
    test_office_std();

    #[cfg(any(feature = "test-joc-2048", feature = "test-mine", feature = "test-sah"))]
    test_games();

    #[cfg(feature = "test-cauta")]
    test_search();

    #[cfg(feature = "test-editor")]
    test_editor_and_settings();

    #[cfg(feature = "test-phase4")]
    test_phase4();

    #[cfg(feature = "test-terminal")]
    test_terminal();

    #[cfg(feature = "test-shell")]
    {
        #[cfg(feature = "test-auto")]
        {
            shell::auto::self_test();
            shell::hubcmd::self_test();
            shell::lucrare::self_test();
            shell::lucrare::resume_if_present();
            #[cfg(feature = "test-auto-agent")]
            test_auto_agent_setup();
            #[cfg(feature = "test-auto-punte")]
            test_auto_punte_setup();
            shell::auto::run_if_present();
        }
        serial_println!("TASTATURA: astept taste");
        shell::run();
    }

    #[cfg(feature = "test-fpu")]
    tests::fpu::run();

    #[cfg(feature = "test-smp")]
    tests::smp::run();

    #[cfg(feature = "test-mem")]
    tests::memory::run();

    #[cfg(feature = "test-threads")]
    tests::threads::run();

    #[cfg(feature = "test-desface")]
    tests::desface::run();

    #[cfg(feature = "test-desface-parquet")]
    tests::desface_parquet::run();

    #[cfg(feature = "test-kronos-calc")]
    tests::kronos::run();

    #[cfg(feature = "test-kronos-kgr")]
    tests::kgr::run();

    #[cfg(feature = "test-kronos-note-mare")]
    tests::note_mare::run();

    #[cfg(feature = "test-kronos-note-ec1")]
    tests::note_ec1::run();

    #[cfg(feature = "test-kronos-reglaj")]
    tests::reglaj::run();

    #[cfg(feature = "test-rights")]
    tests::rights::run();

    #[cfg(feature = "test-note-r4")]
    tests::note_r4::run();

    #[cfg(feature = "test-note-examene")]
    tests::note_examene::run();

    #[cfg(feature = "test-construieste-r4")]
    tests::construieste_r4::run();

    #[cfg(feature = "test-stress")]
    tests::stress::run();

    #[cfg(feature = "test-divzero")]
    // SAFETY: deliberate #DE for the test scenario; the handler stops the kernel.
    unsafe {
        core::arch::asm!("xor edx, edx", "xor eax, eax", "xor ecx, ecx", "div ecx", out("eax") _, out("ecx") _, out("edx") _)
    }

    #[cfg(feature = "test-pagefault")]
    // SAFETY: deliberate read from an unmapped address for the test scenario; the handler stops the kernel.
    unsafe {
        core::ptr::read_volatile(0x0000_7000_dead_b000 as *const u64);
    }

    #[cfg(feature = "test-doublefault")]
    // SAFETY: deliberate: the stack pointer is moved to unmapped memory, so the CPU cannot push the
    // page-fault frame and raises #DF, which must run on its own IST stack.
    unsafe {
        core::arch::asm!("mov rsp, {}", "push rax", in(reg) 0x0000_7000_0000_0000u64, options(noreturn))
    }

    #[cfg(feature = "test-panic")]
    panic!("panica intentionata de test");

    #[cfg(feature = "test-jurnal-panica")]
    drivers::gpu_i6::self_test_panic();

    #[allow(unreachable_code)]
    qemu::finish_test()
}

/// Allocates 10,000 frames, checks they are distinct by writing a marker into each one through the HHDM,
/// frees them and checks the free count returns to its starting value.
#[cfg(feature = "qemu-test")]
fn test_frames() {
    const N: usize = 10_000;
    static mut FRAMES: [u64; N] = [0; N];
    // SAFETY: test-only static used by this single-threaded function.
    let frames = unsafe { &mut *core::ptr::addr_of_mut!(FRAMES) };
    let before = mem::frame::free_frames();
    for (i, slot) in frames.iter_mut().enumerate() {
        let f = mem::frame::alloc_frame().expect("test: memorie insuficienta pentru 10000 de cadre");
        assert!(f % mem::map::PAGE_SIZE == 0, "cadru nealiniat");
        // SAFETY: the frame was just allocated to us and is reachable through the HHDM.
        unsafe { (mem::map::phys_to_virt(f) as *mut u64).write_volatile(i as u64) };
        *slot = f;
    }
    for (i, &f) in frames.iter().enumerate() {
        // SAFETY: same frames as above, still owned by this test.
        let v = unsafe { (mem::map::phys_to_virt(f) as *const u64).read_volatile() };
        assert!(v == i as u64, "cadrul {:#x} a fost dat de doua ori", f);
    }
    for &f in frames.iter() {
        mem::frame::free_frame(f);
    }
    mem::frame::free_frame(frames[0]); // deliberate double free: must be refused
    let after = mem::frame::free_frames();
    assert!(before == after, "scurgere de cadre: {} inainte, {} dupa", before, after);
    info!("test: {} cadre alocate, unice, eliberate; libere inainte={} dupa={}", N, before, after);
}

/// P6-10g: the DMA guard. After the boot, the programs and the tests above (processes created and gone), every page a
/// driver gave its card is still marked used; freeing one is refused and logged; a DMA block lands where asked.
#[cfg(feature = "qemu-test")]
fn test_dma_guard() {
    let (pinned, free, _, lost) = mem::frame::check_pins();
    assert!(free == 0, "paza DMA: {} pagini ale placilor sunt libere in alocator", free);
    assert!(lost == 0, "paza DMA: tabela plina");
    #[cfg(feature = "test-net")]
    assert!(pinned > 0, "paza DMA: placa de retea nu si-a marcat paginile");
    let f = mem::frame::alloc_contiguous_between(4, 16 << 20, 1 << 32).expect("test: bloc DMA intre 16 MiB si 4 GB");
    assert!(f >= 16 << 20 && f + 4 * mem::map::PAGE_SIZE <= 1 << 32, "bloc DMA in afara intervalului: {:#x}", f);
    mem::frame::pin(f, 4, "test");
    let (_, _, refused_before, _) = mem::frame::check_pins();
    let free_before = mem::frame::free_frames();
    mem::frame::free_frame(f + mem::map::PAGE_SIZE); // must be refused: the "card" may still write there
    let (_, free_after_pin, refused_after, _) = mem::frame::check_pins();
    assert!(refused_after == refused_before + 1 && free_after_pin == 0, "paza DMA: eliberarea nu a fost refuzata");
    assert!(mem::frame::free_frames() == free_before, "paza DMA: cadrul a ajuns totusi liber");
    assert!(mem::frame::pinned_by(f + 3 * mem::map::PAGE_SIZE) == Some("test"));
    assert!(mem::frame::pinned_by(f + 4 * mem::map::PAGE_SIZE).is_none());
    info!("test: paza DMA ok ({} pagini ale placilor pazite, bloc de test la {:#x}, eliberare refuzata)", pinned, f);
}

/// Allocates every free frame (including the reclaimed bootloader memory), writes to each one and frees
/// them all: proves nothing still in use (page tables, stack, Limine data) was handed to the allocator.
#[cfg(feature = "qemu-test")]
fn test_all_frames() {
    // Reserve the list first, so the heap does not need to grow while every frame is taken; the count is taken
    // after that, because reserving may itself grow the heap (it takes frames and keeps them).
    let mut frames = alloc::vec::Vec::with_capacity(mem::frame::free_frames() as usize);
    let before = mem::frame::free_frames();
    let mut dma_given = 0u64;
    while let Some(f) = mem::frame::alloc_frame() {
        if mem::frame::pinned_by(f).is_some() {
            dma_given += 1; // a page a card writes to was handed out again: must never happen
            continue; // and never written by the test
        }
        // SAFETY: the frame was just allocated to this test and is reachable through the HHDM.
        unsafe { core::ptr::write_bytes(mem::map::phys_to_virt(f), 0xA5, mem::map::PAGE_SIZE as usize) };
        frames.push(f);
    }
    let n = frames.len() as u64;
    for f in frames.drain(..) {
        mem::frame::free_frame(f);
    }
    drop(frames);
    assert!(dma_given == 0, "paza DMA: {} pagini ale placilor au fost date din nou", dma_given);
    assert!(mem::frame::free_frames() == before, "cadre pierdute dupa testul complet");
    info!("test: toate cele {} cadre libere scrise si eliberate", n);

    #[cfg(feature = "test-rodata")]
    {
        static READ_ONLY: u64 = 0xC1BE;
        // SAFETY: deliberate write to a read-only kernel page; must raise a page fault.
        unsafe { (core::ptr::addr_of!(READ_ONLY) as *mut u64).write_volatile(0) };
    }
}

/// The NVIDIA identity decoding (P6-11) on known register values; nothing touches a card.
#[cfg(feature = "qemu-test")]
fn test_gpu_decode() {
    use drivers::gpu::{decode_nv, nv_architecture, nv_chip_name};
    // BOOT_42 layout: architecture 0x17 (Ampere), implementation 4, revision a1 -> chip 0x174 (GA104).
    let id = decode_nv(0x1740_00a1, 0x1740_a000);
    assert!(id.chip == 0x174 && id.revision == 0x0a, "gpu: BOOT_42 decodat gresit: {:?}", id);
    assert!(nv_chip_name(id.chip) == Some("GA104") && nv_architecture(id.chip) == "Ampere", "gpu: nume gresit");
    // BOOT_42 missing (older chips): BOOT_0 is used.
    let old = decode_nv(0x1640_00a1, 0);
    assert!(old.chip == 0x164 && old.revision == 0xa1, "gpu: BOOT_0 decodat gresit: {:?}", old);
    assert!(nv_architecture(0x120) == "necunoscuta", "gpu: arhitectura inventata");
    info!("test: gpu decodare OK (GA104 din BOOT_42, TU104 din BOOT_0)");
    drivers::gpu::test_esc_clock();
    #[cfg(not(feature = "test-gpu-write"))]
    drivers::gpu::test_bar0_window();
    #[cfg(feature = "test-gpu-write")]
    drivers::gpu::test_write_faults();
}

/// Maps a fresh frame at an unused address, checks writes are visible through the HHDM, then unmaps it.
#[cfg(feature = "qemu-test")]
fn test_paging() {
    use mem::paging;
    const VIRT: u64 = 0xFFFF_C000_0000_0000;
    let f = mem::frame::alloc_frame().expect("test: niciun cadru liber");
    paging::map(VIRT, f, paging::WRITABLE | paging::NO_EXECUTE).expect("test: maparea a esuat");
    assert!(paging::translate(VIRT + 0x123) == Some(f + 0x123), "translate gresit");
    // SAFETY: VIRT was just mapped to frame `f`, which belongs to this test.
    unsafe { (VIRT as *mut u64).write_volatile(0xC1BE_2026) };
    // SAFETY: frame `f` is reachable through the HHDM.
    let seen = unsafe { (mem::map::phys_to_virt(f) as *const u64).read_volatile() };
    assert!(seen == 0xC1BE_2026, "valoarea scrisa nu apare la adresa fizica");
    assert!(paging::map(VIRT, f, paging::WRITABLE) == Err(paging::MapError::AlreadyMapped), "mapare dubla acceptata");
    assert!(paging::unmap(VIRT) == Some(f), "demapare gresita");
    assert!(paging::translate(VIRT).is_none(), "pagina inca mapata dupa demapare");
    mem::frame::free_frame(f);
    info!("test: paginare OK (mapare, scriere, translate, demapare)");

    #[cfg(feature = "test-unmapped")]
    // SAFETY: deliberate access to the page unmapped above; must raise a page fault.
    unsafe {
        (VIRT as *const u64).read_volatile();
    }
}

/// Exercises the heap with a large Vec and many small boxes freed in mixed order.
#[cfg(feature = "qemu-test")]
fn test_heap() {
    use alloc::{boxed::Box, vec::Vec};
    // Other threads (e.g. the network stack finishing DHCP) may allocate or free while the test runs;
    // with interrupts masked nothing else can run, so the before/after comparison only sees this test.
    let flags = sched::irq_save();
    let (used_before, _) = mem::heap::stats();
    {
        let v: Vec<u64> = (0..1_000_000u64).collect();
        let sum: u64 = v.iter().sum();
        assert!(sum == 999_999 * 1_000_000 / 2, "suma gresita in Vec");
    }
    {
        let mut boxes: Vec<Box<[u8; 48]>> = Vec::new();
        for i in 0..10_000u32 {
            boxes.push(Box::new([(i % 251) as u8; 48]));
        }
        for i in (0..boxes.len()).rev().step_by(2) {
            let b = boxes.swap_remove(i);
            assert!(b[0] == (b[47]), "continut Box stricat");
        }
        let s = alloc::format!("{} cutii ramase", boxes.len());
        assert!(s == "5000 cutii ramase", "String gresit");
    }
    let (used_after, mapped) = mem::heap::stats();
    sched::irq_restore(flags);
    // With several processors (test-smp-all) threads on the others may allocate meanwhile: the exact comparison is
    // made by the single-processor scenarios.
    assert!(
        used_after == used_before || sched::running_cpus() > 1,
        "scurgere in heap: {} inainte, {} dupa",
        used_before,
        used_after
    );
    info!("test: heap OK (Vec de 1.000.000, 10.000 Box, String); heap mapat {} KiB", mapped / 1024);
}

/// Checks the APIC timer against the PIT: in 1 second (measured by the PIT) there must be ~100 ticks.
#[cfg(feature = "qemu-test")]
fn test_timer() {
    use arch::x86_64::apic;
    // P6-43: on a loaded emulator (CI, `-smp 4` under TCG) the virtual processors run in turns and the boot processor's
    // timer loses ticks against the PIT: 84-87 seen, even 85 three times in a row. A broken timer is far off (no ticks,
    // a wrong calibration = 2x or 1/2x), so with several processors running the lower bound is 80; and up to 3
    // measurements, one must be inside. The single-processor scenarios keep 90..=110.
    // P6-47 (4 nov): CI saw [74, 75, 74] (and locally [72, 72, 73]) with `-smp 4`: the bound is 60 with several
    // processors, still far above a calibration off by half (50) or a dead timer (0); see BLOCKERS B-006.
    // P6-56 (5 nov): one processor too: CI saw [87, 87, 87] and locally [85, 85, 85] while the host was busy -> 80.
    // P6-480 (15 dec): three equal low numbers were mostly not lost ticks but a wrong calibration (one 10 ms window, late on
    // a busy host: [54, 59, 54] with 1 114 548 counts per period instead of 625 000); repaired in `apic::best_window`, the
    // bounds here are unchanged. What is left below them is ticks the host really lost.
    let low = if sched::running_cpus() > 1 { 60 } else { 80 };
    let mut seen = alloc::vec::Vec::new();
    for _ in 0..3 {
        let start = apic::ticks();
        apic::pit_sleep_ms(1000);
        let n = apic::ticks() - start;
        seen.push(n);
        if (low..=110).contains(&n) {
            break;
        }
    }
    let n = *seen.last().unwrap();
    assert!((low..=110).contains(&n), "temporizator: {:?} intreruperi intr-o secunda la 3 masuratori (asteptat 100)", seen);
    if seen.len() > 1 || n < 90 {
        warn!("temporizator: {:?} intreruperi pe secunda (gazda incarcata); ultima masuratoare buna", seen);
    }
    // `hlt` must wake up on the next timer interrupt. With several processors this thread may run on one whose own
    // timer wakes it without counting the time (only the boot processor counts): a few `hlt` then.
    let before = apic::ticks();
    let mut woke = false;
    for _ in 0..if sched::running_cpus() > 1 { 20 } else { 1 } {
        arch::x86_64::hlt();
        if apic::ticks() > before {
            woke = true;
            break;
        }
    }
    assert!(woke, "hlt nu a fost trezit de temporizator");
    info!("test: temporizator OK ({} intreruperi intr-o secunda)", n);
}

/// Three threads take turns with `yield_now`; the order of their steps proves round-robin switching,
/// and the heap returns to its starting size once their stacks are freed.
#[cfg(feature = "qemu-test")]
fn test_threads() {
    use core::sync::atomic::{AtomicUsize, Ordering};
    static TRACE: [core::sync::atomic::AtomicU8; 32] = [const { core::sync::atomic::AtomicU8::new(0) }; 32];
    static LEN: AtomicUsize = AtomicUsize::new(0);
    // One slot pair per step, reserved at once: with several processors two workers must not interleave name and step.
    fn record(name: u8, step: u8) {
        let i = LEN.fetch_add(2, Ordering::Relaxed);
        TRACE[i].store(name, Ordering::Relaxed);
        TRACE[i + 1].store(step, Ordering::Relaxed);
    }
    fn worker(name: u8) {
        for step in 1..=3u8 {
            record(name, b'0' + step);
            sched::yield_now();
        }
    }
    // The exact order needs cooperative switching only: no timer switches during this test.
    sched::preempt_disable();
    let (heap_before, _) = mem::heap::stats();
    sched::spawn(|| worker(b'A'));
    sched::spawn(|| worker(b'B'));
    sched::spawn(|| worker(b'C'));
    while sched::alive() > 1 {
        sched::yield_now();
    }
    sched::yield_now(); // nothing else to run: must return at once
    let n = LEN.load(Ordering::Relaxed);
    let mut text = alloc::string::String::new();
    for pair in TRACE[..n].chunks(2) {
        text.push(pair[0].load(Ordering::Relaxed) as char);
        text.push(pair[1].load(Ordering::Relaxed) as char);
        text.push(' ');
    }
    if sched::running_cpus() > 1 {
        // Several processors (test-smp-all): the workers may run at the same time, so only each one's own order counts.
        let steps: alloc::vec::Vec<&str> = text.split_whitespace().collect();
        for w in ["A", "B", "C"] {
            let mine: alloc::vec::Vec<&str> = steps.iter().copied().filter(|s| s.starts_with(w)).collect();
            assert!(mine.len() == 3 && mine.windows(2).all(|p| p[0] < p[1]), "ordine gresita a firelor: {}", text);
        }
    } else {
        assert!(text.trim_end() == "A1 B1 C1 A2 B2 C2 A3 B3 C3", "ordine gresita a firelor: {}", text);
    }
    drop(text);
    let (heap_after, _) = mem::heap::stats();
    assert!(
        heap_after == heap_before || sched::running_cpus() > 1,
        "scurgere dupa fire: {} B inainte, {} B dupa",
        heap_before,
        heap_after
    );
    assert!(sched::current_id() == 0, "testul nu ruleaza pe firul 0");
    sched::preempt_enable();
    if sched::running_cpus() > 1 {
        info!("test: fire A, B, C fiecare in ordine (pe mai multe nuclee), stive eliberate");
    } else {
        info!("test: fire A1 B1 C1 A2 B2 C2 A3 B3 C3, stive eliberate");
    }
}

/// Two threads spin without ever yielding; only the timer can switch between them. After one second
/// both must have made progress, in similar amounts.
#[cfg(feature = "qemu-test")]
fn test_preemption() {
    use core::sync::atomic::{AtomicBool, AtomicU64, Ordering};
    static COUNT: [AtomicU64; 2] = [AtomicU64::new(0), AtomicU64::new(0)];
    static STOP: AtomicBool = AtomicBool::new(false);
    fn spin(i: usize) {
        while !STOP.load(Ordering::Relaxed) {
            COUNT[i].fetch_add(1, Ordering::Relaxed);
        }
    }
    let switches_before = sched::switches();
    let ids = [sched::spawn(|| spin(0)), sched::spawn(|| spin(1))];
    let end = arch::x86_64::apic::ticks() + arch::x86_64::apic::HZ;
    while arch::x86_64::apic::ticks() < end {
        arch::x86_64::hlt();
    }
    // Processor time as the scheduler counts it (timer ticks), read before the threads end.
    let t = ids.map(|id| sched::cpu_ticks(id).unwrap_or(0));
    STOP.store(true, Ordering::Relaxed);
    while sched::alive() > 1 {
        arch::x86_64::hlt();
    }
    let (a, b) = (COUNT[0].load(Ordering::Relaxed), COUNT[1].load(Ordering::Relaxed));
    let switches = sched::switches() - switches_before;
    assert!(a > 0 && b > 0, "un fir nu a rulat deloc: {} / {}", a, b);
    // Fairness is judged on scheduler time: loop counts also depend on the emulator, which sometimes
    // pauses the guest for a moment (then the thread running at that time counts less).
    assert!(t[0] <= 3 * t[1] && t[1] <= 3 * t[0], "impartire inegala a procesorului: {:?} tick-uri ({} / {} pasi)", t, a, b);
    info!(
        "test: preemptiune OK ({} comutari intr-o secunda, raport {}:{}, tick-uri {}:{}, pasi {}:{})",
        switches,
        t[0] * 10 / (t[0] + t[1]).max(1),
        t[1] * 10 / (t[0] + t[1]).max(1),
        t[0],
        t[1],
        a / 1000,
        b / 1000
    );
}

/// `sleep_ms` must sleep the requested time (measured in timer ticks); four threads incrementing a counter
/// under a `Mutex` must not lose any increment.
#[cfg(feature = "qemu-test")]
fn test_sleep_and_mutex() {
    use arch::x86_64::apic;
    let start = apic::ticks();
    sched::sleep_ms(500);
    let slept = apic::ticks() - start;
    assert!((50..=55).contains(&slept), "sleep_ms(500) a durat {} ticks (asteptat 50)", slept);

    static COUNTER: sched::Mutex<u64> = sched::Mutex::new(0);
    fn add() {
        for i in 0..10_000u32 {
            let mut c = COUNTER.lock();
            let v = *c;
            if i % 1000 == 0 {
                sched::yield_now(); // give the others a chance to find the lock taken
            }
            *c = v + 1;
        }
    }
    for _ in 0..4 {
        sched::spawn(add);
    }
    while sched::alive() > 1 {
        sched::sleep_ms(10);
    }
    let total = *COUNTER.lock();
    assert!(total == 40_000, "mutex: {} in loc de 40000", total);
    // A refused `try_lock` must leave the lock with its holder (it used to release it).
    let held = COUNTER.lock();
    assert!(COUNTER.try_lock().is_none(), "mutex: try_lock a reusit pe un lacat luat");
    assert!(COUNTER.try_lock().is_none(), "mutex: un try_lock refuzat a eliberat lacatul");
    drop(held);
    assert!(COUNTER.try_lock().is_some(), "mutex: try_lock refuzat pe un lacat liber");
    info!("test: sleep_ms(500) = {} ticks; mutex: 4 fire x 10000 = {}", slept, total);
}

/// Two address spaces map the same user address to different frames: each one sees only its own data,
/// threads running in them see the right one, and destroying them gives every frame back.
#[cfg(feature = "qemu-test")]
fn test_address_spaces() {
    use core::sync::atomic::{AtomicU64, Ordering};
    use mem::{address_space::AddressSpace, paging};
    const VIRT: u64 = 0x0000_0040_0000_0000;
    static SEEN: [AtomicU64; 2] = [AtomicU64::new(0), AtomicU64::new(0)];
    let free_before = mem::frame::free_frames();
    {
        let mut a = AddressSpace::new().expect("test: spatiu A");
        let mut b = AddressSpace::new().expect("test: spatiu B");
        let fa = a.map_new(VIRT, paging::WRITABLE).expect("test: mapare A");
        let fb = b.map_new(VIRT, paging::WRITABLE).expect("test: mapare B");
        assert!(fa != fb && a.translate(VIRT) == Some(fa) && b.translate(VIRT) == Some(fb), "translate gresit");
        assert!(paging::translate(VIRT).is_none(), "adresa utilizator vizibila in tabelele nucleului");
        for (space, value) in [(&a, 0xAAAA_u64), (&b, 0xBBBB)] {
            // Interrupts off: a thread switch in between would load this thread's own tables again.
            let flags = sched::irq_save();
            // SAFETY: VIRT is mapped, writable, in `space`, which shares the kernel half with the current tables.
            unsafe {
                paging::load(space.root());
                (VIRT as *mut u64).write_volatile(value);
                paging::load(paging::kernel_root());
            }
            sched::irq_restore(flags);
        }
        // Threads read VIRT in their own space; the scheduler switches CR3 for them.
        fn read_user(i: usize) {
            // SAFETY: the thread runs in a space where VIRT is mapped (spawned with `spawn_in`).
            let v = unsafe { (VIRT as *const u64).read_volatile() };
            SEEN[i].store(v, Ordering::Relaxed);
        }
        sched::spawn_in(a.root(), || read_user(0));
        sched::spawn_in(b.root(), || read_user(1));
        while sched::alive() > 1 {
            sched::yield_now();
        }
        assert!(paging::cr3() == paging::kernel_root(), "firul 0 nu a revenit la tabelele nucleului");
        let seen = (SEEN[0].load(Ordering::Relaxed), SEEN[1].load(Ordering::Relaxed));
        assert!(seen == (0xAAAA, 0xBBBB), "firele au vazut {:#x} / {:#x}", seen.0, seen.1);
    }
    let free_after = mem::frame::free_frames();
    assert!(free_after == free_before, "cadre pierdute: {} inainte, {} dupa", free_before, free_after);
    info!("test: spatii de adrese separate OK (A vede 0xaaaa, B vede 0xbbbb, cadre eliberate)");
}

// Two tiny ring-3 test programs (position-independent machine code, copied into a process).
#[cfg(feature = "qemu-test")]
core::arch::global_asm!(
    ".pushsection .rodata.usertest, \"a\"",
    ".global user_hello_start", ".global user_hello_end",
    ".global user_fault_start", ".global user_fault_end",
    // write(1, msg, 17); exit(7)
    "user_hello_start:",
    "mov eax, 1", "mov edi, 1", "lea rsi, [rip + 2f]", "mov edx, 17", "syscall",
    "mov eax, 0", "mov edi, 7", "syscall",
    "ud2",
    "2: .ascii \"salut din ring 3\\n\"",
    "user_hello_end:",
    // a bad pointer to write (kernel memory), then a read of kernel memory: must stop only this program
    "user_fault_start:",
    "mov eax, 1", "mov edi, 1", "movabs rsi, 0xffffffff80000000", "mov edx, 8", "syscall",
    "cmp rax, -2", "je 3f", "mov eax, 0", "mov edi, 99", "syscall", // not refused with E_FAULT: exit(99)
    "3: movabs rax, 0xffffffff80000000", "mov rax, [rax]",
    "ud2",
    "user_fault_end:",
    ".popsection",
);

/// Runs the ring-3 test programs: one prints through `write` and exits with 7; the other passes a kernel
/// pointer to `write` (must be refused with E_FAULT, else it exits with 99) and then reads kernel memory (stopped by a page fault, kernel unharmed).
#[cfg(feature = "qemu-test")]
fn test_user_mode() {
    unsafe extern "C" {
        static user_hello_start: u8;
        static user_hello_end: u8;
        static user_fault_start: u8;
        static user_fault_end: u8;
    }
    fn blob(start: *const u8, end: *const u8) -> &'static [u8] {
        // SAFETY: both symbols delimit one block of bytes in .rodata, defined above.
        unsafe { core::slice::from_raw_parts(start, end as usize - start as usize) }
    }
    let hello = blob(core::ptr::addr_of!(user_hello_start), core::ptr::addr_of!(user_hello_end));
    let fault = blob(core::ptr::addr_of!(user_fault_start), core::ptr::addr_of!(user_fault_end));
    let free_before = mem::frame::free_frames();

    // `sysret` must give ring 3 the user selectors on both Intel and AMD (C-23): QEMU always behaves like Intel,
    // so the AMD rule is checked from the STAR value itself.
    let (ss_intel, ss_amd, cs) = arch::x86_64::syscall::sysret_selectors();
    assert!(
        ss_intel == arch::x86_64::gdt::USER_DATA && ss_amd == arch::x86_64::gdt::USER_DATA && cs == arch::x86_64::gdt::USER_CODE,
        "sysret: SS Intel {:#x}, SS AMD {:#x}, CS {:#x}",
        ss_intel,
        ss_amd,
        cs
    );
    info!("test: sysret: SS={:#x} CS={:#x} pe Intel si pe AMD", ss_amd, cs);

    let id = proc::spawn_flat(hello).expect("test: nu pot porni programul");
    let code = proc::wait(id);
    assert!(code == 7, "programul a iesit cu {} in loc de 7", code);

    let id = proc::spawn_flat(fault).expect("test: nu pot porni programul");
    let code = proc::wait(id);
    assert!(code == -1, "programul cu eroare a iesit cu {} in loc de -1", code);

    // A program that never makes a system call (jmp $) is stopped from the timer interrupt.
    let id = proc::spawn_flat(&[0xEB, 0xFE]).expect("test: nu pot porni programul");
    sched::sleep_ms(30);
    assert!(proc::kill(id), "kill: programul nu exista");
    let code = proc::wait(id);
    assert!(code == syscall::EXIT_KILLED, "programul oprit a iesit cu {}", code);

    while sched::alive() > 1 {
        sched::sleep_ms(10); // let the exited threads be reaped
    }
    let free_after = mem::frame::free_frames();
    assert!(free_after == free_before, "cadre pierdute dupa procese: {} inainte, {} dupa", free_before, free_after);
    info!("test: mod utilizator OK (cod 7; programul cu eroare oprit, nucleul continua; bucla infinita oprita cu kill)");
}

/// The initrd is in the root ramfs; files can be created, written, read and removed; bad paths fail cleanly.
#[cfg(feature = "qemu-test")]
fn test_files() {
    use fs::{FsError, Kind};
    let names = |dir: &str| -> alloc::string::String {
        let list = fs::list(dir).unwrap_or_default();
        list.iter().map(|(n, k)| if *k == Kind::Dir { alloc::format!("{}/", n) } else { n.clone() }).collect::<alloc::vec::Vec<_>>().join(" ")
    };
    info!("test: / = {}; /bin = {}", names("/"), names("/bin"));
    let motd = fs::read_all("/etc/motd").expect("test: /etc/motd");
    assert!(motd == b"Bun venit in Cyber Universe OS!\n", "continut /etc/motd gresit");
    let (heap_before, _) = mem::heap::stats();
    fs::create("/tmp", Kind::Dir).expect("test: mkdir /tmp");
    fs::create("/tmp/nota.txt", Kind::File).expect("test: creare fisier");
    fs::write("/tmp/nota.txt", 0, b"salut").unwrap();
    fs::write("/tmp/nota.txt", 5, b", lume").unwrap();
    assert!(fs::read_all("/tmp/nota.txt").unwrap() == b"salut, lume", "citire gresita");
    assert!(fs::remove("/tmp") == Err(FsError::NotEmpty), "director plin sters");
    fs::remove("/tmp/nota.txt").unwrap();
    fs::remove("/tmp").unwrap();
    let (heap_after, _) = mem::heap::stats();
    assert!(heap_after == heap_before, "scurgere in ramfs: {} B", heap_after as i64 - heap_before as i64);
    assert!(fs::read_all("/nu/exista") == Err(FsError::NotFound), "cale inexistenta");
    assert!(fs::read_all("/etc") == Err(FsError::IsADirectory), "director citit ca fisier");
    assert!(fs::create("/etc/motd/x", Kind::File) == Err(FsError::NotADirectory), "fisier folosit ca director");
    assert!(fs::kind("relativ") == Err(FsError::InvalidPath), "cale relativa acceptata");
    info!("test: ramfs OK (/etc/motd citit; creare, scriere, citire, stergere; erori: {})", FsError::NotFound.message());
}

/// The test disk (GPT + FAT32, built by tools/build.sh) is mounted at /disk, from memory (`test-disk`) or
/// read through the AHCI driver (`test-ahci`): long names, a sub-directory, a 100 KiB file over many
/// clusters whose checksum matches the one computed at build time, reads from the middle, read-only.
#[cfg(any(feature = "test-disk", feature = "test-ahci", feature = "test-nvme", feature = "test-usbdisk"))]
fn test_disk_files(at: &str) {
    use fs::{FsError, Kind};
    let list = fs::list(at).expect("test: discul lipseste");
    let names: alloc::vec::Vec<_> = list.iter().map(|(n, k)| if *k == Kind::Dir { alloc::format!("{}/", n) } else { n.clone() }).collect();
    info!("test: {} = {}", at, names.join(", "));
    assert!(fs::read_all(&alloc::format!("{}/salut.txt", at)).unwrap() == b"salut de pe disc\n", "salut.txt gresit");
    assert!(fs::read_all(&alloc::format!("{}/Un nume lung de fisier.txt", at)).is_ok(), "nume lung negasit");
    assert!(fs::read_all(&alloc::format!("{}/SALUT.TXT", at)).is_ok(), "numele nu sunt comparate fara majuscule");
    let data = fs::read_all(&alloc::format!("{}/docs/mare.bin", at)).expect("test: mare.bin");
    let mut h: u64 = 0xcbf2_9ce4_8422_2325;
    for &b in &data {
        h = (h ^ b as u64).wrapping_mul(0x0100_0000_01b3);
    }
    let expected = fs::read_all(&alloc::format!("{}/docs/mare.fnv", at)).unwrap();
    let hex = alloc::format!("{:016x}\n", h);
    assert!(data.len() == 100 * 1024 && hex.as_bytes() == &expected[..], "mare.bin: {} octeti, suma {}", data.len(), hex.trim());
    let mut part = [0u8; 1000];
    assert!(fs::read(&alloc::format!("{}/docs/mare.bin", at), 50_000, &mut part) == Ok(1000), "citire de la mijloc");
    assert!(part.iter().enumerate().all(|(i, &b)| b == (((50_000 + i) * 7) ^ ((50_000 + i) >> 8)) as u8), "continut gresit la mijloc");
    // P6-29: in pieces of 7000 bytes (FAT32 continues from where the last read stopped), then pieces from before it.
    let want = |at: usize| ((at * 7) ^ (at >> 8)) as u8;
    let mut piece = alloc::vec![0u8; 7000];
    let mut off = 0;
    while off < 100 * 1024 {
        let n = fs::read(&alloc::format!("{}/docs/mare.bin", at), off as u64, &mut piece).expect("test: citire pe bucati");
        assert!(n == piece.len().min(100 * 1024 - off), "bucata la {}: {} octeti", off, n);
        assert!(piece[..n].iter().enumerate().all(|(i, &b)| b == want(off + i)), "bucata gresita la {}", off);
        off += n;
    }
    for off in [90_000usize, 3, 40_960, 0] {
        let n = fs::read(&alloc::format!("{}/docs/mare.bin", at), off as u64, &mut piece).unwrap();
        assert!(piece[..n].iter().enumerate().all(|(i, &b)| b == want(off + i)), "bucata inapoi gresita la {}", off);
    }
    assert!(fs::write(&alloc::format!("{}/salut.txt", at), 0, b"x") == Err(FsError::ReadOnly), "scriere acceptata pe FAT32");

    info!("test: disc OK (nume lungi, 100 KiB cu suma {}, doar citire)", hex.trim());
}

/// Writes on the test disk (a copy marked with `cyber.rw`, through AHCI): new folders and files (short
/// and long names), writes across clusters, overwrite, a gap, deletion, a folder that grows past one
/// cluster. tools/after-fatwrite.sh then checks the image with fsck.fat and mtools.
#[cfg(feature = "test-fatwrite")]
fn test_fat_write() {
    use fs::{FsError, Kind};
    let pattern = |i: usize| ((i * 13) ^ (i >> 7)) as u8;
    fs::create("/disk/scris", Kind::Dir).expect("test: mkdir /disk/scris");
    let long = "/disk/scris/Fisier Nou Lung.txt";
    fs::create(long, Kind::File).expect("test: fisier cu nume lung");
    let mut want: alloc::vec::Vec<u8> = (0..10_000).map(pattern).collect();
    assert!(fs::write(long, 0, &want[..3000]) == Ok(3000) && fs::write(long, 3000, &want[3000..]) == Ok(7000), "scriere");
    assert!(fs::read_all(long).unwrap() == want, "citire dupa scriere");
    fs::write(long, 5000, b"CYBER").unwrap();
    want[5000..5005].copy_from_slice(b"CYBER");
    assert!(fs::read_all(long).unwrap() == want && fs::size(long) == Ok(10_000), "suprascriere la mijloc");

    fs::create("/disk/scris/gol.bin", Kind::File).unwrap();
    fs::write("/disk/scris/gol.bin", 1500, b"X").unwrap();
    let gap = fs::read_all("/disk/scris/gol.bin").unwrap();
    assert!(gap.len() == 1501 && gap[..1500].iter().all(|&b| b == 0) && gap[1500] == b'X', "golul nu e plin cu zerouri");

    fs::create("/disk/SCURT.TXT", Kind::File).unwrap();
    fs::write("/disk/SCURT.TXT", 0, b"salut din Cyber Universe\n").unwrap();
    assert!(fs::create("/disk/scurt.txt", Kind::File) == Err(FsError::AlreadyExists), "nume dublu acceptat");

    fs::create("/disk/scris/sterge.txt", Kind::File).unwrap();
    fs::write("/disk/scris/sterge.txt", 0, &[7u8; 2000]).unwrap();
    fs::remove("/disk/scris/sterge.txt").expect("test: stergere");
    assert!(fs::read_all("/disk/scris/sterge.txt") == Err(FsError::NotFound), "fisier sters inca exista");

    fs::create("/disk/scris/sub", Kind::Dir).unwrap();
    fs::create("/disk/scris/sub/a.txt", Kind::File).unwrap();
    assert!(fs::remove("/disk/scris/sub") == Err(FsError::NotEmpty), "director plin sters");
    fs::remove("/disk/scris/sub/a.txt").unwrap();
    fs::remove("/disk/scris/sub").expect("test: director gol");

    // 512-byte clusters hold 16 entries: 20 files (plus "." and "..") make the folder grow.
    fs::create("/disk/scris/multe", Kind::Dir).unwrap();
    for i in 0..20 {
        let p = alloc::format!("/disk/scris/multe/fisier-{:02}.txt", i);
        fs::create(&p, Kind::File).unwrap();
        fs::write(&p, 0, p.as_bytes()).unwrap();
    }
    let list = fs::list("/disk/scris/multe").unwrap();
    assert!(list.len() == 20, "{} fisiere in /disk/scris/multe", list.len());
    assert!(fs::read_all("/disk/scris/multe/fisier-19.txt").unwrap() == b"/disk/scris/multe/fisier-19.txt", "ultimul fisier");
    // P6-61: a folder renamed in place, then moved into another folder and back to the root (its ".." follows the
    // parent; fsck.fat checks it in tools/after-fatwrite.sh). It cannot go inside itself.
    fs::create("/disk/scris/dosar", Kind::Dir).unwrap();
    fs::create("/disk/scris/dosar/b.txt", Kind::File).unwrap();
    fs::write("/disk/scris/dosar/b.txt", 0, b"b\n").unwrap();
    fs::rename("/disk/scris/dosar", "/disk/scris/Dosar Redenumit").expect("test: redenumire director");
    fs::rename("/disk/scris/Dosar Redenumit", "/disk/scris/multe/dosar").expect("test: mutare director");
    fs::rename("/disk/scris/multe/dosar", "/disk/mutat").expect("test: mutare director in radacina");
    assert!(fs::read_all("/disk/mutat/b.txt").unwrap() == b"b\n", "fisierul din directorul mutat");
    assert!(fs::kind("/disk/scris/dosar") == Err(FsError::NotFound), "numele vechi al directorului a ramas");
    assert!(fs::rename("/disk/mutat", "/disk/mutat/in") == Err(FsError::InvalidPath), "director mutat in el insusi");
    fs::create("/disk/scris/gol2", Kind::Dir).unwrap();
    fs::rename("/disk/scris/gol2", "/disk/scris/multe/gol2").expect("test: mutare director gol");
    assert!(fs::read_all("/disk/salut.txt").unwrap() == b"salut de pe disc\n", "fisierele vechi s-au stricat");
    info!("test: scriere FAT32 OK (nume scurte si lungi, 10000 octeti peste clustere, gol, stergere, director marit, director redenumit si mutat)");
    // P6-442 (C-197: the board's 1.1 GB checkpoint still ~65 s): the SATA commands of a big write (1 MiB in 64 KiB pieces
    // = 2048 clusters of 512 bytes) and of its removal. Before: every new cluster linked again one by one (~4 one-sector
    // commands per cluster) and freed one by one (~4 more); now one read + write per FAT sector (128 clusters) and copy.
    {
        use core::sync::atomic::Ordering::Relaxed;
        let big: alloc::vec::Vec<u8> = (0..1usize << 20).map(|i| ((i * 31) ^ (i >> 9)) as u8).collect();
        let clusters = big.len() / 512;
        for (path, keep) in [("/disk/scris/mare.bin", true), ("/disk/scris/mare-sters.bin", false)] {
            fs::create(path, Kind::File).unwrap();
            let c0 = drivers::ahci::COMMANDS.load(Relaxed);
            for (k, piece) in big.chunks(64 * 1024).enumerate() {
                assert!(fs::write(path, (k * 64 * 1024) as u64, piece) == Ok(piece.len()), "scrierea mare");
            }
            let c1 = drivers::ahci::COMMANDS.load(Relaxed);
            assert!(fs::read_all(path).unwrap() == big, "citirea mare dupa scriere");
            let w = c1 - c0;
            assert!(w * 2 <= clusters as u64, "test: fat mare P6-442: {} comenzi SATA pentru {} clustere scrise (astept cel mult {})", w, clusters, clusters / 2);
            if keep {
                info!("test: fat P6-442: scrierea a 1 MiB ({} clustere, bucati de 64 KiB): {} comenzi SATA", clusters, w);
                continue;
            }
            let c2 = drivers::ahci::COMMANDS.load(Relaxed);
            fs::remove(path).expect("test: stergerea fisierului mare");
            let r = drivers::ahci::COMMANDS.load(Relaxed) - c2;
            assert!(r * 16 <= clusters as u64, "test: fat P6-442: {} comenzi SATA pentru {} clustere sterse (astept cel mult {})", r, clusters, clusters / 16);
            assert!(fs::read_all(path) == Err(FsError::NotFound), "fisierul mare sters inca exista");
            info!("test: fat P6-442: stergerea a {} clustere: {} comenzi SATA", clusters, r);
        }
        // A shorter truncate frees the rest one FAT sector at a time too (the file keeps its first 100 000 bytes).
        let c3 = drivers::ahci::COMMANDS.load(Relaxed);
        fs::truncate("/disk/scris/mare.bin", 100_000).expect("test: scurtarea fisierului mare");
        let t = drivers::ahci::COMMANDS.load(Relaxed) - c3;
        assert!(t * 16 <= clusters as u64, "test: fat P6-442: {} comenzi SATA la scurtare", t);
        assert!(fs::read_all("/disk/scris/mare.bin").unwrap() == big[..100_000], "fisierul scurtat");
        info!("test: fat P6-442: scurtarea la 100000 de octeti: {} comenzi SATA; fat mare P6-442 OK", t);
    }
    // P6-100: fs::flush reaches the SATA disk as FLUSH CACHE EXT (QEMU's disk accepts it).
    let before = drivers::ahci::FLUSHES.load(core::sync::atomic::Ordering::Relaxed);
    fs::flush("/disk/scris").expect("test: golirea discului SATA");
    let after = drivers::ahci::FLUSHES.load(core::sync::atomic::Ordering::Relaxed);
    assert!(after > before, "test: FLUSH CACHE EXT nu a fost trimis la discul SATA");
    info!("test: ahci: FLUSH CACHE EXT trimis si acceptat ({} -> {})", before, after);
}

/// P6-551 (C-203, PLAN-OS 3.6), scenarios `pornire-ssd` (the disk of tools/build.sh: copy A, copy B, the data partition; a
/// stick next to it) and `pornire-ssd-una` (one partition for the OS and the data, no stick): the OS started from the own
/// disk finds its version, its update files and its data on the right partition.
#[cfg(feature = "test-pornire-ssd")]
fn test_own_boot() {
    use fs::{FsError, Kind, vfs::same_place};
    let line = |p: &str| fs::read_all(p).ok().map(|b| alloc::string::String::from_utf8_lossy(&b).trim().into()).unwrap_or(alloc::string::String::new());
    assert!(fs::started_from_own_disk(), "test: pornirea de pe discul propriu nu e recunoscuta");
    assert!(fs::own_disk_writable(), "test: /disk nu e scriibil");
    assert!(fs::kind("/usb/boot/kernel") == Ok(Kind::File), "test: /usb nu e partitia de pornire");
    assert!(acasa::root().0 == "/usb", "test: acasa: {:?}", acasa::root());
    revenire::write_file("/usb/proba-551.txt", b"551").expect("test: scriere pe partitia de pornire");
    if fs::kind("/disk/date-a-si-b.txt").is_ok() {
        assert!(line("/usb/VERSIUNE") == "os-A" && versiune::running().as_deref() == Some("os-A"), "test: versiunea: {}", line("/usb/VERSIUNE"));
        assert!(fs::kind("/disk/proba-551.txt") == Err(FsError::NotFound) && !same_place("/usb/x", "/disk/x"), "test: /usb si /disk trebuie sa fie doua partitii");
        info!("test: pornire ssd: copia A e /usb, partitia de date e /disk (nu copia B)");
        // The stick next to the disk: read only, its keys hidden from the programs, the NVIDIA folder found there.
        assert!(fs::kind("/usb2/firmware/nvidia/ga102/gsp") == Ok(Kind::Dir), "test: stick-ul nu e la /usb2");
        assert!(fs::create("/usb2/x.txt", Kind::File) == Err(FsError::ReadOnly), "test: stick-ul se poate scrie");
        assert!(proc::rights::is_secret("/usb2/github.token") && proc::rights::is_kernel_only("/usb2/hub/live.cheie"), "test: cheile de pe stick");
        // P6-569: what the disk does not have is taken from the stick; what it has stays the disk's own.
        assert!(fs::on_stick("/usb/firmware/nvidia/ga102/gsp") == "/usb2/firmware/nvidia/ga102/gsp" && fs::on_stick("/usb/VERSIUNE") == "/usb/VERSIUNE" && fs::on_stick("/usb/nicaieri") == "/usb/nicaieri", "test: on_stick");
        let rows = shell::antrenare_copiaza_pachet::command(&["S569_proba"]);
        assert!(rows.iter().any(|r| r.contains("sursa /usb2/antrenare/pachete/S569_proba: 4 fisiere")), "test: pachetul de pe stick: {:?}", rows);
        info!("test: pornire ssd: pachetul lipsa de pe disc e luat de pe stick (/usb2)");
        info!("test: pornire ssd: stick-ul la /usb2, doar citire, cheile lui ascunse");
    } else {
        assert!(fs::kind("/usb2").is_err(), "test: /usb2 fara stick");
        assert!(line("/disk/proba-551.txt") == "551" && same_place("/usb/antrenare/x", "/disk/ANTRENARE/x"), "test: /usb si /disk: o singura partitie");
        assert!(!same_place("/usb/antrenare", "/disk/antrenare/x") && !same_place("/usb/a", "/disk/b") && !same_place("/usb/a", "/a"), "test: same_place");
        // A copy "from the stick to the own disk" would have removed its own source.
        for d in ["/usb/antrenare", "/usb/antrenare/pachet", "/usb/antrenare/date"] {
            fs::create(d, Kind::Dir).expect("test: dosar");
        }
        for f in ["/usb/antrenare/pachet/SHA256SUMS", "/usb/antrenare/date/index.json"] {
            revenire::write_file(f, b"nu ma sterge").expect("test: fisier");
        }
        for rows in [shell::antrenare_copiaza_pachet::command(&[]), shell::antrenare_copiaza_date::command(&[])] {
            assert!(rows.iter().any(|r| r.contains("REFUZAT") && r.contains("acelasi dosar")), "test: copia pe ea insasi: {:?}", rows);
        }
        assert!(line("/usb/antrenare/pachet/SHA256SUMS") == "nu ma sterge" && line("/usb/antrenare/date/index.json") == "nu ma sterge", "test: sursa stearsa");
        info!("test: pornire ssd: o singura partitie, /usb si /disk sunt acelasi loc; copia pe ea insasi refuzata");
    }
    let _ = fs::remove("/usb/proba-551.txt");
    info!("test: pornire ssd OK");
}

/// P6-100 (C-148 point 5), scenario `disc-propriu`: an NVMe disk like the workstation's (GPT: EFI FAT32 without
/// cyber.rw, a FAT32 data partition WITH cyber.rw and kronos/, a Linux partition) next to the usual SATA test disk, and a
/// writable stick. /disk must be the marked partition; the inventory lists every partition; a write ends with an NVMe
/// Flush; the gpu journal opens on /disk and is copied to the stick when closed; #513 is looked for on /disk first.
#[cfg(feature = "test-disc-propriu")]
fn test_own_disk() {
    use core::sync::atomic::Ordering;
    use fs::Kind;
    assert!(fs::own_disk_writable(), "test: /disk nu e partitia cu cyber.rw a discului propriu");
    let rows = block::inventory();
    for r in &rows {
        info!("test: discuri: {}", r);
    }
    let has = |a: &str, b: &str| rows.iter().any(|r| r.contains(a) && r.contains(b));
    assert!(has("nvme: disc", "MiB"), "test: inventarul nu are discul NVMe");
    assert!(has("nvme partitia 1 (GPT, EFI (sistem))", "FAT, fara cyber.rw"), "test: inventarul: partitia EFI");
    assert!(has("nvme partitia 2 (GPT, date de baza", "FAT, are cyber.rw"), "test: inventarul: partitia marcata");
    assert!(has("nvme partitia 3 (GPT, Linux)", "format necunoscut"), "test: inventarul: partitia Linux");
    assert!(has("ahci portul 0: disc SATA", "FLUSH CACHE EXT da"), "test: inventarul: discul SATA");
    assert!(has("sata partitia 1 (GPT, date de baza", "fara cyber.rw"), "test: inventarul: partitia discului SATA");
    assert!(has("montat la /disk: nvme partitia 2", "cyber.rw"), "test: inventarul: ce e montat");
    info!("test: discul propriu: inventarul OK ({} randuri)", rows.len());

    let before = drivers::nvme::FLUSHES.load(Ordering::Relaxed);
    fs::create("/disk/golire.txt", Kind::File).expect("test: fisier pe discul propriu");
    fs::write("/disk/golire.txt", 0, b"P6-100").expect("test: scriere pe discul propriu");
    fs::flush("/disk/golire.txt").expect("test: golirea discului NVMe");
    let after = drivers::nvme::FLUSHES.load(Ordering::Relaxed);
    assert!(after > before, "test: Flush nu a fost trimis la discul NVMe");
    info!("test: nvme: Flush trimis si acceptat ({} -> {})", before, after);

    // P6-146 (C-158 point 7): chunked data, safe rewrites, a rewrite cut by a power loss, flushing every disk.
    {
        use fs::bucati::{self, Recovered};
        let base = "/disk/date-proba";
        let data: alloc::vec::Vec<u8> = (0..200_000u32).map(|i| (i % 251) as u8).collect();
        bucati::write_chunked(base, 0, &data, 64 * 1024).expect("test: bucati: scrierea");
        let c = bucati::chunks(base);
        assert!(c.len() == 4 && c[0].1 == 65536 && c[3].1 == 200_000 - 3 * 65536, "test: bucati: {:?}", c);
        assert!(bucati::size_chunked(base) == Ok(200_000), "test: bucati: marimea totala");
        assert!(bucati::read_all_chunked(base).unwrap() == data, "test: bucati: citite inapoi difera");
        let mut mid = [0u8; 300];
        assert!(bucati::read_chunked(base, 131_000, &mut mid) == Ok(300) && mid[..] == data[131_000..131_300], "test: bucati: peste granita");
        bucati::write_chunked(base, 200_000, b"coada", 64 * 1024).expect("test: bucati: adaugarea la sfarsit");
        assert!(bucati::size_chunked(base) == Ok(200_005), "test: bucati: dupa adaugare");
        assert!(bucati::write_chunked(base, 0, b"x", bucati::CHUNK_MAX + 1).is_err(), "test: bucati: bucata peste 4 GiB trebuie refuzata");
        info!("test: bucati: 200000 octeti in 4 bucati de 64 KiB, cititi inapoi identic (si peste granita), bucata peste 4 GiB refuzata");
        assert!(bucati::remove_chunked(base) == Ok(4), "test: bucati: stergerea");

        let f = "/disk/sigur.txt";
        bucati::write_safe(f, b"versiunea 1").expect("test: golirea sigura (1)");
        bucati::write_safe(f, b"versiunea 2").expect("test: golirea sigura (2)");
        assert!(fs::read_all(f).unwrap() == b"versiunea 2", "test: golirea sigura: continutul");
        assert!(fs::kind("/disk/sigur.txt.vechi").is_err() && fs::kind("/disk/sigur.txt.nou").is_err(), "test: golirea sigura: resturi");
        // A power cut after the old file was moved aside and while the new one was half written.
        fs::rename(f, "/disk/sigur.txt.vechi").unwrap();
        fs::create("/disk/sigur.txt.nou", Kind::File).unwrap();
        fs::write("/disk/sigur.txt.nou", 0, b"versiu").unwrap();
        assert!(bucati::recover(f) == Ok(Recovered::OldBack), "test: golirea sigura: refacerea dupa pana");
        assert!(fs::read_all(f).unwrap() == b"versiunea 2" && fs::kind("/disk/sigur.txt.nou").is_err(), "test: golirea sigura: versiunea veche");
        // A cut after the new file was in place: only the leftover old one goes.
        fs::create("/disk/sigur.txt.vechi", Kind::File).unwrap();
        assert!(bucati::recover(f) == Ok(Recovered::OldRemoved), "test: golirea sigura: restul vechi");
        info!("test: golirea sigura: rescriere fara resturi; dupa o pana la jumatate versiunea veche e pusa la loc");
        fs::remove(f).unwrap();

        // P6-609 (Z9-1 + Z9-2, e25-revizie-os): a power cut in the middle of a rename leaves one file under two names.
        // (1) The first rename of write_safe (path -> .vechi) cut after the new entry: `recover` drops only the extra
        // name; the data stays allocated (a file written afterwards must not take its clusters).
        let (old, new) = ("/disk/sigur.txt.vechi", "/disk/sigur.txt.nou");
        bucati::write_safe(f, b"versiunea 1").unwrap();
        fs::create(new, Kind::File).unwrap();
        fs::write(new, 0, b"versiunea 2").unwrap();
        fs::flush(new).unwrap();
        fs::fat32::RENAME_CUT.store(2, Ordering::SeqCst);
        fs::rename(f, old).unwrap();
        assert!(fs::read_all(f).unwrap() == b"versiunea 1" && fs::read_all(old).unwrap() == b"versiunea 1", "test: Z9-1: starea primei redenumiri taiate");
        assert!(bucati::recover(f) == Ok(Recovered::OldBack), "test: Z9-1: refacerea dupa prima redenumire taiata");
        let filler: alloc::vec::Vec<u8> = alloc::vec![0x5A; 256 * 1024];
        fs::create("/disk/umplutura.bin", Kind::File).unwrap();
        fs::write("/disk/umplutura.bin", 0, &filler).unwrap();
        assert!(fs::read_all(f).unwrap() == b"versiunea 1", "test: Z9-1: versiunea 1 pierduta dupa prima redenumire taiata");
        assert!(fs::kind(old).is_err() && fs::kind(new).is_err(), "test: Z9-1: resturi dupa prima redenumire taiata");
        fs::remove("/disk/umplutura.bin").unwrap();
        info!("test: Z9-1: prima redenumire taiata (sigur.txt si .vechi = acelasi fisier): ramane versiunea 1, datele ei raman ocupate");
        // (2) The second rename (.nou -> path) cut right after the new entry (its size still 0): `recover` finishes it.
        fs::create(new, Kind::File).unwrap();
        fs::write(new, 0, b"versiunea 2").unwrap();
        fs::flush(new).unwrap();
        fs::rename(f, old).unwrap();
        fs::fat32::RENAME_CUT.store(1, Ordering::SeqCst);
        fs::rename(new, f).unwrap();
        assert!(fs::read_all(f).unwrap().is_empty(), "test: Z9-1: starea celei de-a doua redenumiri taiate");
        assert!(bucati::recover(f) == Ok(Recovered::OldRemoved), "test: Z9-1: refacerea dupa a doua redenumire taiata");
        let filler2: alloc::vec::Vec<u8> = alloc::vec![0xA5; 256 * 1024];
        fs::create("/disk/umplutura.bin", Kind::File).unwrap();
        fs::write("/disk/umplutura.bin", 0, &filler2).unwrap();
        assert!(fs::read_all(f).unwrap() == b"versiunea 2", "test: Z9-1: versiunea 2 pierduta dupa a doua redenumire taiata");
        assert!(fs::kind(old).is_err() && fs::kind(new).is_err(), "test: Z9-1: resturi dupa a doua redenumire taiata");
        fs::remove("/disk/umplutura.bin").unwrap();
        fs::remove(f).unwrap();
        info!("test: Z9-1: a doua redenumire taiata (sigur.txt de 0 octeti si .nou = acelasi fisier): versiunea 2 pusa la loc, intreaga");

        // R16-1 (e25-revizie-os; QEMU probe by e25-integrator): the write_file of the bound programs renames `<f>.part -> <f>`;
        // a cut after the second flush leaves both names on the same clusters. Removing the leftover `.part` must drop only
        // its name: a file written afterwards must not take the clusters `<f>` still uses.
        let (a, part) = ("/disk/r16a.txt", "/disk/r16a.txt.part");
        let data: alloc::vec::Vec<u8> = (0..20_000u32).map(|i| b"unu-doi-trei"[(i % 12) as usize]).collect();
        fs::create(part, Kind::File).unwrap();
        fs::write(part, 0, &data).unwrap();
        fs::flush(part).unwrap();
        fs::fat32::RENAME_CUT.store(2, Ordering::SeqCst);
        fs::rename(part, a).unwrap();
        assert!(fs::read_all(a).unwrap() == data && fs::read_all(part).unwrap() == data, "test: R16-1: starea redenumirii taiate");
        fs::remove(part).unwrap();
        assert!(fs::kind(part).is_err() && fs::read_all(a).unwrap() == data, "test: R16-1: dupa stergerea lui .part");
        let filler3: alloc::vec::Vec<u8> = alloc::vec![0x3C; 256 * 1024];
        fs::create("/disk/r16b.bin", Kind::File).unwrap();
        fs::write("/disk/r16b.bin", 0, &filler3).unwrap();
        fs::flush("/disk/r16b.bin").unwrap();
        assert!(fs::read_all(a).unwrap() == data, "test: R16-1: fisierul ramas a pierdut datele dupa un fisier nou");
        assert!(fs::read_all("/disk/r16b.bin").unwrap() == filler3, "test: R16-1: fisierul nou stricat");
        fs::remove("/disk/r16b.bin").unwrap();
        fs::remove(a).unwrap();
        info!("test: R16-1: .part sters dupa o redenumire taiata: ramane doar numele celalalt, datele lui raman ocupate");

        let before = drivers::nvme::FLUSHES.load(Ordering::Relaxed);
        let line = fs::flush_all();
        assert!(line.contains("golite") && !line.contains("refuzate"), "test: {}", line);
        assert!(drivers::nvme::FLUSHES.load(Ordering::Relaxed) > before, "test: flush_all nu a golit discul NVMe");
        info!("test: {}", line);
        let (rows, ok) = bucati::self_check();
        for r in &rows {
            info!("test: {}", r);
        }
        assert!(ok, "test: disc proba");
    }

    drivers::gpu_i6::self_test_own_disk();

    assert!(shell::ciclu::k513_path() == Some(shell::ciclu::K513_DISK), "test: ciclul nu ia #513 de pe discul propriu");
    let id = proc::spawn_path("/bin/kronos", &["kronos", "--n", "1", "Buna"]).expect("test: /bin/kronos");
    let code = proc::wait(id);
    info!("test: discul propriu: kronos a iesit cu codul {} (modelul de proba nu e #513 adevarat)", code);
    info!("test: discul propriu OK (inventar, Flush, jurnalul gpu, modelul)");
}

/// P6-83 (C-113): the `gpu` journal's way of writing (a header, then one line at a time, each followed by a sync) on a
/// 64 GiB FAT32 stick with 32 KiB clusters, whose first free cluster is the last one of the disk (offsets past 4 GiB,
/// then the search wraps to the start of the FAT). Then a sync the stick refuses as an unknown command (as Adrian's
/// Kingston may) must be tolerated. tools/after-fat-mare.sh checks the image with fsck.fat and reads the journal back.
#[cfg(feature = "test-fat-mare")]
fn test_fat_mare() {
    use crate::drivers::usb::storage;
    use fs::Kind;
    let dir = "/usb/raport";
    fs::create(dir, Kind::Dir).expect("test: fat mare: dosarul raport");
    let path = "/usb/raport/gpu-jurnal-001.txt";
    fs::create(path, Kind::File).expect("test: fat mare: fisierul jurnal");
    let head = b"# jurnal de proba P6-83 (C-113)\n";
    fs::write(path, 0, head).expect("test: fat mare: antetul");
    fs::flush(path).expect("test: fat mare: sincronizarea dupa antet");
    let mut want = head.to_vec();
    for i in 0..800 {
        let line = alloc::format!("[{:5}.000000] gpu: rand de proba {:04} pe stick-ul FAT32 de 64 GB\n", i, i);
        let n = fs::write(path, want.len() as u64, line.as_bytes()).unwrap_or_else(|e| panic!("test: fat mare: randul {}: {}", i + 1, e.message()));
        fs::flush(path).unwrap_or_else(|e| panic!("test: fat mare: sincronizarea randului {}: {}", i + 1, e.message()));
        assert!(n == line.len(), "randul {}: {} octeti scrisi", i + 1, n);
        want.extend_from_slice(line.as_bytes());
    }
    assert!(want.len() > 32 * 1024, "jurnalul trebuie sa treaca de un cluster");
    assert!(fs::read_all(path).unwrap() == want, "test: fat mare: jurnalul citit inapoi difera");
    info!("test: fat mare: 800 de randuri ({} octeti, peste {} clustere de 32 KiB), fiecare sincronizat", want.len(), want.len().div_ceil(32 * 1024));
    info!("test: fat mare: {}", storage::timing_line());
    // A stick without SYNCHRONIZE CACHE: refused once (ILLEGAL REQUEST), noted, then skipped; writing goes on.
    storage::test_unknown_sync(true);
    fs::flush(path).expect("test: fat mare: sincronizarea refuzata trebuie tolerata");
    fs::flush(path).expect("test: fat mare: a doua sincronizare (sarita)");
    storage::test_unknown_sync(false);
    let tail = b"# dupa sincronizarea refuzata\n";
    fs::write(path, want.len() as u64, tail).expect("test: fat mare: scriere dupa refuz");
    fs::flush(path).expect("test: fat mare: sincronizare dupa refuz");
    want.extend_from_slice(tail);
    assert!(fs::read_all(path).unwrap() == want, "test: fat mare: jurnalul final difera");
    info!("test: fat mare: {}", storage::timing_line());
    test_fat_mare_copy();
    test_fat_mare_big_writes();
    info!("test: fat mare OK (64 GB, clustere de 32 KiB, sincronizare refuzata tolerata)");
}

/// P6-740 (C-221 (B), 137 KB/s to the workstation's stick): the same 4 MiB written in 1 MiB pieces with 4 KiB per
/// WRITE(10) (the default) and with `usb scriere mare` (64 KiB): both read back byte for byte, and the big one needs at
/// least ~8 times fewer commands (data: 1 024 -> 64; the file system's own small writes stay the same).
#[cfg(feature = "test-fat-mare")]
fn test_fat_mare_big_writes() {
    use crate::drivers::usb::storage;
    use fs::Kind;
    const MIB: usize = 1 << 20;
    const PIECES: usize = 4;
    let byte = |i: usize| (i.wrapping_mul(2_246_822_519) >> 11) as u8;
    let mut piece = alloc::vec![0u8; MIB];
    let mut one = |path: &str, big: bool| -> (u64, u64, u64) {
        storage::set_big_writes(big);
        fs::create(path, Kind::File).expect("test: fat mare: scriere mare: fisierul");
        let (n0, b0, us0) = storage::write_stats();
        for k in 0..PIECES {
            for (j, b) in piece.iter_mut().enumerate() {
                *b = byte(k * MIB + j);
            }
            fs::write(path, (k * MIB) as u64, &piece).expect("test: fat mare: scriere mare: o bucata");
        }
        fs::flush(path).expect("test: fat mare: scriere mare: golirea");
        let (n1, b1, us1) = storage::write_stats();
        let all = fs::read_all(path).expect("test: fat mare: scriere mare: recitirea");
        assert!(all.len() == PIECES * MIB, "test: fat mare: scriere mare: {} octeti in loc de {}", all.len(), PIECES * MIB);
        if let Some(i) = all.iter().enumerate().position(|(i, &b)| b != byte(i)) {
            panic!("test: fat mare: scriere {} KiB: octetul {} recitit altfel", if big { 64 } else { 4 }, i);
        }
        (n1 - n0, b1 - b0, us1 - us0)
    };
    let (ns, bs, us_s) = one("/usb/raport/scriere-4k.bin", false);
    let (nb, bb, us_b) = one("/usb/raport/scriere-64k.bin", true);
    storage::set_big_writes(false);
    info!(
        "test: fat mare: scriere 4 MiB: 4 KiB pe comanda = {} comenzi WRITE(10), {} KiB, {} ms; 64 KiB pe comanda = {} comenzi, {} KiB, {} ms",
        ns, bs >> 10, us_s / 1000, nb, bb >> 10, us_b / 1000
    );
    assert!(ns >= (PIECES * MIB / 4096) as u64, "test: fat mare: 4 KiB pe comanda: doar {} comenzi", ns);
    assert!(nb * 8 <= ns, "test: fat mare: 64 KiB pe comanda: {} comenzi, nu de 8 ori mai putine decat {}", nb, ns);
    info!("test: fat mare: scrierea de 64 KiB pe comanda OK (aceiasi octeti, de {} ori mai putine comenzi)", ns / nb.max(1));
}

/// P6-592: a large file grown piece by piece (as `copiaza` does: read 1 MiB of the source, write it at the end of the copy)
/// no longer walks its whole chain at every piece, and the read of the source is not sent back to its start by the writes
/// of the copy. Then the saved end must not lie: a write in the middle, a cut, a removed file whose clusters go to a new one.
#[cfg(feature = "test-fat-mare")]
fn test_fat_mare_copy() {
    use core::sync::atomic::Ordering;
    use fs::Kind;
    use fs::fat32::CHAIN_STEPS;
    const MIB: usize = 1 << 20;
    const PIECES: usize = 24;
    let byte = |i: usize| (i.wrapping_mul(2_654_435_761) >> 13) as u8;
    let src = "/usb/raport/sursa.bin";
    let dst = "/usb/raport/copie.bin";
    fs::create(src, Kind::File).expect("test: fat mare: sursa");
    let mut piece = alloc::vec![0u8; MIB];
    for k in 0..PIECES {
        for (j, b) in piece.iter_mut().enumerate() {
            *b = byte(k * MIB + j);
        }
        fs::write(src, (k * MIB) as u64, &piece).expect("test: fat mare: scrierea sursei");
    }
    fs::create(dst, Kind::File).expect("test: fat mare: copia");
    let before = CHAIN_STEPS.load(Ordering::Relaxed);
    for k in 0..PIECES {
        let n = fs::read(src, (k * MIB) as u64, &mut piece).expect("test: fat mare: citirea sursei");
        assert!(n == MIB, "test: fat mare: bucata {} citita pe jumatate ({})", k, n);
        fs::write(dst, (k * MIB) as u64, &piece).expect("test: fat mare: scrierea copiei");
    }
    let steps = CHAIN_STEPS.load(Ordering::Relaxed) - before;
    // 24 MiB = 768 clusters of 32 KiB in each file. Walked from the start at each piece (as before P6-592): ~9 000 steps
    // for the copy alone (32 × (0 + 1 + … + 23)) and as many for the source; from the saved ends: ~2 per cluster read.
    info!("test: fat mare: copia de {} MiB in bucati de 1 MiB: {} pasi prin FAT ({} clustere in fiecare fisier)", PIECES, steps, PIECES * MIB / (32 * 1024));
    assert!(steps < 2_500, "test: fat mare: copia parcurge lantul de la capat ({} pasi prin FAT)", steps);
    let check = |path: &str, len: usize, what: &str| {
        let all = fs::read_all(path).unwrap_or_else(|e| panic!("test: fat mare: {}: {}", what, e.message()));
        assert!(all.len() == len, "test: fat mare: {}: {} octeti in loc de {}", what, all.len(), len);
        if let Some(i) = all.iter().enumerate().position(|(i, &b)| b != byte(i)) {
            panic!("test: fat mare: {}: octetul {} difera", what, i);
        }
    };
    check(dst, PIECES * MIB, "copia");
    // A write in the middle (the whole chain walked), then one more piece at the end (the saved end still true).
    let mid = piece[7..1000].to_vec(); // the last piece of the source, written over bytes 7..1000 of piece 5
    fs::write(dst, (5 * MIB + 7) as u64, &mid).expect("test: fat mare: scriere la mijloc");
    for (j, b) in piece.iter_mut().enumerate() {
        *b = byte(PIECES * MIB + j);
    }
    fs::write(dst, (PIECES * MIB) as u64, &piece).expect("test: fat mare: inca o bucata");
    let mut want = alloc::vec![0u8; (PIECES + 1) * MIB];
    for (i, b) in want.iter_mut().enumerate() {
        *b = byte(i);
    }
    want[5 * MIB + 7..5 * MIB + 1000].copy_from_slice(&mid);
    assert!(fs::read_all(dst).unwrap() == want, "test: fat mare: copia dupa scrierea la mijloc difera");
    // Cut to 3 MiB + 100 (the chain cut: the saved end forgotten), then grown again by a piece.
    fs::truncate(dst, (3 * MIB + 100) as u64).expect("test: fat mare: taierea copiei");
    fs::write(dst, (3 * MIB + 100) as u64, &piece).expect("test: fat mare: scriere dupa taiere");
    want.truncate(3 * MIB + 100);
    want.extend_from_slice(&piece);
    assert!(fs::read_all(dst).unwrap() == want, "test: fat mare: copia dupa taiere difera");
    // The source removed; a new file takes its clusters and grows: nothing of the old chains is used.
    fs::remove(src).expect("test: fat mare: stergerea sursei");
    let other = "/usb/raport/alt.bin";
    fs::create(other, Kind::File).expect("test: fat mare: fisierul nou");
    for k in 0..3 {
        piece.fill(0x40 + k as u8);
        fs::write(other, (k * MIB) as u64, &piece).expect("test: fat mare: fisierul nou, o bucata");
        fs::write(dst, want.len() as u64, &piece[..4096]).expect("test: fat mare: copia, o bucata");
        want.extend_from_slice(&piece[..4096]);
    }
    let got = fs::read_all(other).unwrap();
    assert!(got.len() == 3 * MIB && (0..3).all(|k| got[k * MIB..(k + 1) * MIB].iter().all(|&b| b == 0x40 + k as u8)), "test: fat mare: fisierul nou difera");
    assert!(fs::read_all(dst).unwrap() == want, "test: fat mare: copia de la urma difera");
    fs::remove(other).expect("test: fat mare: stergerea fisierului nou");
    fs::remove(dst).expect("test: fat mare: stergerea copiei");
    fs::flush("/usb").expect("test: fat mare: sincronizarea de la urma");
    info!("test: fat mare: copia pe bucati OK (scriere la mijloc, taiere, clusterele unui fisier sters luate de altul)");
}

/// Module manager on a copy of the test disk marked for writing: dependency checks, install, start
/// (the program says hello and keeps running), stop (killed), uninstall. `salut` is installed again at
/// the end for the shell's `mod list`; tools/after-modules.sh checks the disk with fsck.fat.
#[cfg(feature = "test-modules")]
fn test_modules() {
    use modmgr::ModError;
    let names = || modmgr::installed().unwrap().into_iter().map(|m| m.name).collect::<alloc::vec::Vec<_>>();
    assert!(names().is_empty(), "module instalate de la inceput");
    let r = modmgr::install("/disk/pachete/cere-salut.cum");
    assert!(r == Err(ModError::MissingDependency("salut".into())), "dependenta lipsa acceptata: {:?}", r);
    let m = modmgr::install("/disk/pachete/salut.cum").expect("test: instalare salut");
    assert!(m.version == "1.0" && m.start.as_deref() == Some("bin/salut"), "module.toml citit gresit: {:?}", m);
    assert!(modmgr::install("/disk/pachete/salut.cum") == Err(ModError::AlreadyInstalled), "instalat de doua ori");
    modmgr::install("/disk/pachete/cere-salut.cum").expect("test: instalare cere-salut");
    assert!(names() == ["salut", "cere-salut"], "lista: {:?}", names());
    assert!(fs::read_all("/disk/modules/cere-salut/docs/citeste.txt").is_ok(), "fisierele modulului lipsesc");
    assert!(modmgr::remove("salut") == Err(ModError::NeededBy("cere-salut".into())), "sters desi e necesar");

    let id = modmgr::start("salut").expect("test: pornire salut");
    sched::sleep_ms(300);
    assert!(modmgr::is_running("salut") && proc::running(id), "programul modulului nu merge");
    assert!(modmgr::start("salut") == Err(ModError::Running), "pornit de doua ori");
    assert!(modmgr::remove("cere-salut").is_ok(), "stergere cere-salut");
    assert!(modmgr::remove("salut") == Err(ModError::Running), "sters in timp ce merge");
    modmgr::stop("salut").expect("test: oprire salut");
    assert!(!modmgr::is_running("salut") && !proc::running(id), "programul modulului inca merge");
    modmgr::remove("salut").expect("test: stergere salut");
    assert!(fs::kind("/disk/modules/salut") == Err(fs::FsError::NotFound) && names().is_empty(), "directorul modulului a ramas");
    while sched::alive() > 1 {
        sched::sleep_ms(10);
    }
    modmgr::install("/disk/pachete/salut.cum").expect("test: reinstalare salut");
    info!("test: module OK (dependente, instalare, pornire, oprire, stergere)");
}

/// System apps with simulated mouse clicks and keys: the monitor lists the running programs and stops
/// one; the file manager copies a file into another folder, deletes it and goes back up (on a copy of
/// the test disk marked for writing).
#[cfg(feature = "test-sysapps")]
fn test_system_apps() {
    use drivers::keyboard::{Key, push_key};
    use input::{MouseEvent, push_mouse};
    let wait_for = |what: &str, ok: &dyn Fn() -> bool| {
        let deadline = arch::x86_64::apic::ticks() + 10 * arch::x86_64::apic::HZ;
        while !ok() {
            assert!(arch::x86_64::apic::ticks() < deadline, "test aplicatii: {}", what);
            sched::sleep_ms(10);
        }
    };
    // Moves the cursor to (x, y) and clicks the left button.
    let click = |x: usize, y: usize| {
        let (cx, cy) = ui::cursor().expect("test: serverul grafic nu merge");
        push_mouse(MouseEvent { dx: (x as isize - cx as isize) as i16, dy: (y as isize - cy as isize) as i16, buttons: 0 });
        push_mouse(MouseEvent { dx: 0, dy: 0, buttons: 1 });
        push_mouse(MouseEvent { dx: 0, dy: 0, buttons: 0 });
        sched::sleep_ms(250);
    };
    let key = |c: Key| {
        push_key(c);
        sched::sleep_ms(250);
    };
    let top_is = |id: u64| ui::top_window().is_some_and(|(o, _)| o == id);

    // Monitor: two programs; stop the first (demo).
    let demo = proc::spawn_path("/bin/demo", &["demo"]).expect("test: demo");
    wait_for("demo nu porneste", &|| top_is(demo));
    let monitor = proc::spawn_path("/bin/monitor", &["monitor"]).expect("test: monitor");
    wait_for("monitorul nu porneste", &|| top_is(monitor));
    sched::sleep_ms(300);
    let (_, (mx, my)) = ui::top_window().unwrap();
    click(mx + 40, my + 60 + 10); // row 0 = demo
    key(Key::Char('o'));
    assert!(proc::wait(demo) == syscall::EXIT_KILLED, "demo nu a fost oprit de monitor");

    // Files, started in /disk: rows .., docs/, pachete/, cyber.rw, salut.txt, Un nume lung de fisier.txt
    let files = proc::spawn_path("/bin/files", &["files", "/disk"]).expect("test: files");
    wait_for("managerul de fisiere nu porneste", &|| top_is(files));
    sched::sleep_ms(300);
    let (_, (fx, fy)) = ui::top_window().unwrap();
    let row = |i: usize| (fx + 100, fy + 48 + i * 20 + 10);
    let (x, y) = row(4);
    click(x, y);
    key(Key::Char('c'));
    let (x, y) = row(1);
    click(x, y);
    key(Key::Enter);
    key(Key::Char('v'));
    wait_for("copierea nu a ajuns pe disc", &|| fs::read_all("/disk/docs/salut.txt").is_ok_and(|d| d == b"salut de pe disc\n"));
    let (x, y) = row(3); // in /disk/docs: .., mare.bin, mare.fnv, salut.txt
    click(x, y);
    key(Key::Char('s'));
    wait_for("stergerea nu a ajuns pe disc", &|| fs::kind("/disk/docs/salut.txt") == Err(fs::FsError::NotFound));
    click(fx + 20, fy + 14); // the "Sus" button
    serial_println!("SYSAPPS: captura");
    sched::sleep_ms(1500); // the harness saves the screen now
    key(Key::Char('q'));
    assert!(proc::wait(files) == 0, "files nu a iesit cu 0");
    wait_for("monitorul nu e deasupra", &|| top_is(monitor));
    key(Key::Char('q'));
    assert!(proc::wait(monitor) == 0, "monitorul nu a iesit cu 0");
    wait_for("serverul grafic nu se opreste", &|| !ui::running());
    info!("test: aplicatii de sistem OK (monitor: lista si oprire; fisiere: copiere, lipire, stergere, navigare)");
}

/// P6-61 (C-84 item 7): the file manager on the stick (a writable copy of a Release-like stick at /usb): started
/// and moved to the recycle bin (P6-TUF-04): put back, moved again, deleted for good after a second `s`, the bin emptied.
/// and deleted with everything in it only after a second `s`.
#[cfg(feature = "test-files-usb")]
fn test_files_usb() {
    use drivers::keyboard::{Key, push_key};
    use input::{MouseEvent, push_mouse};
    let wait_for = |what: &str, ok: &dyn Fn() -> bool| {
        let deadline = arch::x86_64::apic::ticks() + 10 * arch::x86_64::apic::HZ;
        while !ok() {
            assert!(arch::x86_64::apic::ticks() < deadline, "test files-usb: {}", what);
            sched::sleep_ms(10);
        }
    };
    let click = |x: usize, y: usize| {
        let (cx, cy) = ui::cursor().expect("test: serverul grafic nu merge");
        push_mouse(MouseEvent { dx: (x as isize - cx as isize) as i16, dy: (y as isize - cy as isize) as i16, buttons: 0 });
        push_mouse(MouseEvent { dx: 0, dy: 0, buttons: 1 });
        push_mouse(MouseEvent { dx: 0, dy: 0, buttons: 0 });
        sched::sleep_ms(250);
    };
    let key = |c: Key| {
        push_key(c);
        sched::sleep_ms(200);
    };
    let top_is = |id: u64| ui::top_window().is_some_and(|(o, _)| o == id);
    let src = fs::read_all("/usb/docs/mare.bin").expect("test: /usb/docs/mare.bin");

    // Without arguments: /usb. Rows: .., docs/, pachete/, then the 4 files
    let files = proc::spawn_path("/bin/files", &["files"]).expect("test: files");
    wait_for("managerul de fisiere nu porneste", &|| top_is(files));
    sched::sleep_ms(300);
    let (_, (fx, fy)) = ui::top_window().unwrap();
    let row = |i: usize| (fx + 100, fy + 48 + i * 20 + 10);
    let (x, y) = row(1);
    click(x, y);
    key(Key::Char('c')); // the folder docs
    key(Key::Char('n')); // /usb/dosar-nou, selected
    wait_for("dosarul nou nu a aparut", &|| fs::kind("/usb/dosar-nou") == Ok(fs::Kind::Dir));
    key(Key::Enter);
    key(Key::Char('v'));
    wait_for("dosarul copiat nu a ajuns pe stick", &|| fs::read_all("/usb/dosar-nou/docs/mare.fnv").is_ok());
    assert!(fs::read_all("/usb/dosar-nou/docs/mare.bin").is_ok_and(|d| d == src), "copia lui mare.bin difera");
    key(Key::Backspace); // back in /usb, dosar-nou still selected (row 2)
    key(Key::Char('r'));
    for _ in 0.."dosar-nou".len() {
        key(Key::Backspace);
    }
    for c in "copie".chars() {
        key(Key::Char(c));
    }
    key(Key::Enter);
    wait_for("redenumirea nu a ajuns pe stick", &|| fs::kind("/usb/copie/docs") == Ok(fs::Kind::Dir));
    assert!(fs::kind("/usb/dosar-nou") == Err(fs::FsError::NotFound), "numele vechi a ramas");
    // P6-TUF-04: the recycle bin. `s` moves the folder to /usb/.cos at once (it can be put back)...
    let (x, y) = row(1); // .., copie/, docs/, pachete/ (the bin is hidden)
    click(x, y);
    key(Key::Char('s'));
    wait_for("dosarul nu a ajuns in cos", &|| fs::kind("/usb/.cos/copie/docs") == Ok(fs::Kind::Dir));
    assert!(fs::kind("/usb/copie") == Err(fs::FsError::NotFound), "dosarul a ramas pe loc");
    assert!(fs::read_all("/usb/.cos/.unde").is_ok_and(|d| d == b"copie\t/usb/copie\n"), "cosul nu tine minte locul");
    // ... `b` opens the bin (.., copie/), `i` puts it back where it was ...
    key(Key::Char('b'));
    let (x, y) = row(1);
    click(x, y);
    key(Key::Char('i'));
    wait_for("dosarul nu s-a intors din cos", &|| fs::read_all("/usb/copie/docs/mare.bin").is_ok_and(|d| d == src));
    assert!(fs::kind("/usb/.cos/copie") == Err(fs::FsError::NotFound), "dosarul repus a ramas si in cos");
    // ... in the bin, `s` deletes for good only after a second `s` ...
    key(Key::Backspace); // /usb: .., copie/, docs/, pachete/
    let (x, y) = row(1);
    click(x, y);
    key(Key::Char('s'));
    wait_for("dosarul nu a ajuns a doua oara in cos", &|| fs::kind("/usb/.cos/copie") == Ok(fs::Kind::Dir));
    key(Key::Char('b'));
    let (x, y) = row(1);
    click(x, y);
    key(Key::Char('s'));
    sched::sleep_ms(300);
    assert!(fs::kind("/usb/.cos/copie") == Ok(fs::Kind::Dir), "s-a sters definitiv fara al doilea s");
    key(Key::Char('s'));
    wait_for("stergerea definitiva nu a ajuns pe stick", &|| fs::kind("/usb/.cos/copie") == Err(fs::FsError::NotFound));
    assert!(fs::read_all("/usb/docs/mare.bin").is_ok_and(|d| d == src), "originalul s-a schimbat");
    // ... and `g` twice empties the bin.
    key(Key::Backspace);
    key(Key::Char('n')); // /usb/dosar-nou, selected
    wait_for("al doilea dosar nou nu a aparut", &|| fs::kind("/usb/dosar-nou") == Ok(fs::Kind::Dir));
    key(Key::Char('s'));
    wait_for("dosarul nou nu a ajuns in cos", &|| fs::kind("/usb/.cos/dosar-nou") == Ok(fs::Kind::Dir));
    key(Key::Char('b'));
    serial_println!("FILES-USB: captura");
    sched::sleep_ms(1500); // the harness saves the screen now (the bin, with "din /usb")
    key(Key::Char('g'));
    sched::sleep_ms(300);
    assert!(fs::kind("/usb/.cos/dosar-nou") == Ok(fs::Kind::Dir), "cosul s-a golit fara al doilea g");
    key(Key::Char('g'));
    wait_for("cosul nu s-a golit", &|| fs::kind("/usb/.cos/dosar-nou") == Err(fs::FsError::NotFound));
    key(Key::Char('q'));
    assert!(proc::wait(files) == 0, "files nu a iesit cu 0");
    info!("test: manager de fisiere pe stick OK (dosar nou, copiere de dosar, redenumire, cos: mutare, repunere, stergere definitiva, golire)");
}

/// P6-TUF-10: Files on the test disk: the three sort orders, an address typed after a click on the path (a file: its
/// folder with it selected), a binary file not sent to the editor, the preview of a text file.
#[cfg(feature = "test-files2")]
fn test_files_comfort() {
    use drivers::keyboard::{Key, push_key};
    use input::{MouseEvent, push_mouse};
    let wait_for = |what: &str, ok: &dyn Fn() -> bool| {
        let deadline = arch::x86_64::apic::ticks() + 10 * arch::x86_64::apic::HZ;
        while !ok() {
            assert!(arch::x86_64::apic::ticks() < deadline, "test files2: {}", what);
            sched::sleep_ms(10);
        }
    };
    let key = |c: Key| {
        push_key(c);
        sched::sleep_ms(200);
    };
    let files = proc::spawn_path("/bin/files", &["files", "/disk"]).expect("test: files");
    wait_for("managerul de fisiere nu porneste", &|| ui::top_window().is_some_and(|(o, _)| o == files));
    sched::sleep_ms(300);
    key(Key::Char('z')); // by size
    key(Key::Char('z')); // by type
    key(Key::Char('z')); // by name again
    let (_, (fx, fy)) = ui::top_window().unwrap();
    let (cx, cy) = ui::cursor().expect("test: serverul grafic nu merge");
    push_mouse(MouseEvent { dx: (fx as isize + 100 - cx as isize) as i16, dy: (fy as isize + 38 - cy as isize) as i16, buttons: 0 });
    push_mouse(MouseEvent { dx: 0, dy: 0, buttons: 1 });
    push_mouse(MouseEvent { dx: 0, dy: 0, buttons: 0 });
    sched::sleep_ms(300); // the address bar, with "/disk" in it
    for c in "/docs/mare.bin".chars() {
        key(Key::Char(c));
    }
    key(Key::Enter);
    key(Key::Enter); // mare.bin is selected: binary, not opened
    key(Key::Char('j')); // mare.fnv: text, previewed on the right
    serial_println!("FILES2: captura");
    sched::sleep_ms(1500); // the harness saves the screen now
    key(Key::Char('q'));
    assert!(proc::wait(files) == 0, "files nu a iesit cu 0");
    info!("test: files mai comod OK (sortare, adresa, fisier binar, previzualizare)");
}

/// P6-TUF-05: the log viewer `/bin/jurnale` with simulated keys: the system log (a search finds one warning
/// logged here), the levels, then a report file from the test disk (`tests/disk/jurnale/raport/`) with its levels.
#[cfg(feature = "test-jurnale")]
fn test_log_viewer() {
    use drivers::keyboard::{Key, push_key};
    let wait_for = |what: &str, ok: &dyn Fn() -> bool| {
        let deadline = arch::x86_64::apic::ticks() + 10 * arch::x86_64::apic::HZ;
        while !ok() {
            assert!(arch::x86_64::apic::ticks() < deadline, "test jurnale: {}", what);
            sched::sleep_ms(10);
        }
    };
    let key = |c: Key| {
        push_key(c);
        sched::sleep_ms(200);
    };
    let top_is = |id: u64| ui::top_window().is_some_and(|(o, _)| o == id);
    info!("jurnale-test: un rand obisnuit");
    warn!("jurnale-test: avertisment zumzet de proba");
    let viewer = proc::spawn_path("/bin/jurnale", &["jurnale"]).expect("test: jurnale");
    wait_for("vizualizatorul nu porneste", &|| top_is(viewer));
    sched::sleep_ms(300);
    key(Key::Char('/'));
    for c in "zumzet".chars() {
        key(Key::Char(c));
    }
    key(Key::Enter);
    key(Key::Escape); // leaves the program: the search is done, so Esc = quit
    assert!(proc::wait(viewer) == 0, "jurnale nu a iesit cu 0");
    let viewer = proc::spawn_path("/bin/jurnale", &["jurnale"]).expect("test: jurnale");
    wait_for("vizualizatorul nu porneste a doua oara", &|| top_is(viewer));
    sched::sleep_ms(300);
    key(Key::Char('l')); // warnings and errors
    key(Key::Char('l')); // errors only
    key(Key::Char('l')); // all again
    key(Key::Char('2')); // the reports
    key(Key::Enter); // the newest (the only one)
    key(Key::Char('l'));
    key(Key::Char('l'));
    serial_println!("JURNALE: captura");
    sched::sleep_ms(1500); // the harness saves the screen now
    key(Key::Backspace);
    key(Key::Char('q'));
    assert!(proc::wait(viewer) == 0, "jurnale nu a iesit cu 0 a doua oara");
    info!("test: vizualizatorul de jurnale OK (cautare, niveluri, rapoarte de pe disc)");
}

/// P6-TUF-06: "Despre sistem" shows the facts and `s` saves them to /disk/raport/despre-sistem.txt (no stick here).
#[cfg(feature = "test-despre")]
fn test_about() {
    use drivers::keyboard::{Key, push_key};
    let wait_for = |what: &str, ok: &dyn Fn() -> bool| {
        let deadline = arch::x86_64::apic::ticks() + 10 * arch::x86_64::apic::HZ;
        while !ok() {
            assert!(arch::x86_64::apic::ticks() < deadline, "test despre: {}", what);
            sched::sleep_ms(10);
        }
    };
    let about = proc::spawn_path("/bin/despre", &["despre"]).expect("test: despre");
    wait_for("fereastra nu porneste", &|| ui::top_window().is_some_and(|(o, _)| o == about));
    sched::sleep_ms(300);
    push_key(Key::Char('s'));
    let path = "/disk/raport/despre-sistem.txt";
    wait_for("textul nu s-a salvat", &|| fs::read_all(path).is_ok());
    let text = alloc::string::String::from_utf8(fs::read_all(path).unwrap()).expect("test: text UTF-8");
    for key in ["sistem: Cyber Universe OS ", "procesor: ", "memorie: ", "ecran: ", "placa video: ", "retea: ", "pornit de: "] {
        assert!(text.lines().any(|l| l.starts_with(key)), "test despre: lipseste {}", key);
    }
    assert!(!text.to_ascii_lowercase().contains("serie"), "test despre: un numar de serie in text");
    serial_println!("DESPRE: captura");
    sched::sleep_ms(1500); // the harness saves the screen now
    push_key(Key::Char('q'));
    assert!(proc::wait(about) == 0, "despre nu a iesit cu 0");
    info!("test: despre sistem OK ({} randuri salvate)", text.lines().count());
}

/// P6-TUF-07: a new VERSIUNE on the stick (as `actualizeaza` leaves it) = "restart needed": the kernel says so, the
/// desktop puts the notice on its bar and "Despre sistem" lists it.
#[cfg(feature = "test-repornire")]
fn test_restart_needed() {
    use drivers::keyboard::{Key, push_key};
    let wait_for = |what: &str, ok: &dyn Fn() -> bool| {
        let deadline = arch::x86_64::apic::ticks() + 10 * arch::x86_64::apic::HZ;
        while !ok() {
            assert!(arch::x86_64::apic::ticks() < deadline, "test repornire: {}", what);
            sched::sleep_ms(10);
        }
    };
    assert!(versiune::running().as_deref() == Some("test usb-pick"), "test repornire: versiunea de la pornire nu e tinuta minte");
    assert!(versiune::restart_needed().is_none(), "test repornire: cere repornire fara actualizare");
    let desktop = proc::spawn_path("/bin/desktop", &["desktop"]).expect("test: /bin/desktop");
    sched::sleep_ms(1000);
    // What `actualizeaza` does last: a new VERSIUNE on the stick.
    fs::remove("/usb/VERSIUNE").expect("test: VERSIUNE veche");
    fs::create("/usb/VERSIUNE", fs::Kind::File).expect("test: VERSIUNE noua");
    fs::write("/usb/VERSIUNE", 0, b"os-999 proba\n").expect("test: scrierea VERSIUNE");
    let pair = versiune::restart_needed().expect("test repornire: nu cere repornire dupa versiunea noua");
    assert!(pair == ("test usb-pick".into(), "os-999 proba".into()), "test repornire: perechea gresita");
    sched::sleep_ms(6000); // the desktop looks every 5 seconds
    let about = proc::spawn_path("/bin/despre", &["despre"]).expect("test: /bin/despre");
    wait_for("Despre sistem nu porneste", &|| ui::top_window().is_some_and(|(o, _)| o == about));
    sched::sleep_ms(500);
    serial_println!("REPORNIRE: captura");
    sched::sleep_ms(1500); // the harness saves the screen now
    push_key(Key::Char('q'));
    assert!(proc::wait(about) == 0, "despre nu a iesit cu 0");
    proc::kill(desktop);
    proc::wait(desktop);
    info!("test: repornire necesara OK (versiunea de la pornire, anuntul pe desktop si in Despre sistem)");
}

/// P6-TUF-08 (centre 09:35, variant A): "Versiunea anterioara" in Despre sistem runs `porneste vechi`: the running
/// version and the one in boot/vechi/ swap places (every byte checked), it is refused while auto/teste.txt is on the
/// stick, and a second swap brings everything back.
/// P6-TUF-11, scenario `cadere`: two programs crash (a fault, a panic); each gets its report on the stick, the
/// desktop shows the notice, a click hides it, and the system goes on.
#[cfg(feature = "test-cadere")]
fn test_crash_report() {
    use input::{MouseEvent, push_mouse};
    let text = |p: &str| alloc::string::String::from_utf8_lossy(&fs::read_all(p).unwrap_or_default()).into_owned();
    assert!(cadere::count() == 0, "test cadere: caderi inainte de test (codul de proba al nucleului nu se numara)");
    let desktop = proc::spawn_path("/bin/desktop", &["desktop"]).expect("test: /bin/desktop");
    sched::sleep_ms(1500);
    let fault = proc::spawn_path("/bin/hello", &["hello", "cade"]).expect("test: hello cade");
    let code = proc::wait(fault);
    assert!(code == -1, "test cadere: hello cade a iesit cu {}", code);
    let report = text("/usb/raport/cadere-hello.txt");
    assert!(report.contains("cauza: page fault (#PF)") && report.contains("acces la adresa 0x8 (pointer nul)"), "test cadere: raportul caderii:\n{}", report);
    assert!(report.contains("-- ultimele randuri din jurnalul sistemului --") && report.contains("proces oprit: page fault (#PF)"), "test cadere: jurnalul lipseste din raport:\n{}", report);
    serial_println!("test: cadere: raportul caderii are cauza, ora si {} randuri", report.lines().count());
    let panic = proc::spawn_path("/bin/hello", &["hello", "panica"]).expect("test: hello panica");
    let code = proc::wait(panic);
    assert!(code == 101, "test cadere: hello panica a iesit cu {}", code);
    let report = text("/usb/raport/cadere-hello.txt");
    assert!(report.contains("cauza: panica: panica de proba (scenariul cadere)"), "test cadere: raportul panicii:\n{}", report);
    assert!(cadere::count() == 2, "test cadere: {} caderi in loc de 2", cadere::count());
    for l in cadere::shell_lines() {
        serial_println!("{}", l);
    }
    sched::sleep_ms(6000); // the desktop looks every 5 seconds
    serial_println!("CADERE: captura");
    sched::sleep_ms(1500); // the harness saves the screen now
    // A click on the notice hides it.
    let (w, h) = ui::screen_size().expect("test: fara ecran");
    let (cx, cy) = ui::cursor().expect("test: serverul grafic nu merge");
    let (x, y) = (w.min(2560) / 3, h - 16);
    push_mouse(MouseEvent { dx: (x as isize - cx as isize) as i16, dy: (y as isize - cy as isize) as i16, buttons: 0 });
    push_mouse(MouseEvent { dx: 0, dy: 0, buttons: 1 });
    push_mouse(MouseEvent { dx: 0, dy: 0, buttons: 0 });
    sched::sleep_ms(1000);
    assert!(proc::running(desktop), "test cadere: desktopul s-a oprit");
    proc::kill(desktop);
    proc::wait(desktop);
    serial_println!("test: cadere: doar programele s-au oprit, sistemul merge OK");
}

/// P6-TUF-12, scenario `lansator`: the launcher opened from the desktop's "Cauta" button and by a letter typed on
/// the desktop; searches by name, by title and by purpose; Enter starts the first hit.
#[cfg(feature = "test-lansator")]
fn test_launcher() {
    use drivers::keyboard::{Key, push_key};
    use input::{MouseEvent, push_mouse};
    let wait_for = |what: &str, ok: &dyn Fn() -> bool| {
        let deadline = arch::x86_64::apic::ticks() + 10 * arch::x86_64::apic::HZ;
        while !ok() {
            assert!(arch::x86_64::apic::ticks() < deadline, "test lansator: {}", what);
            sched::sleep_ms(50);
        }
    };
    let top_named = |name: &str| -> Option<u64> {
        let (owner, _) = ui::top_window()?;
        proc::list().into_iter().find(|(id, n)| *id == owner && n == name).map(|(id, _)| id)
    };
    let typed = |s: &str| {
        for c in s.chars() {
            push_key(Key::Char(c));
            sched::sleep_ms(120);
        }
        sched::sleep_ms(300);
    };
    let clear = || {
        for _ in 0..8 {
            push_key(Key::Backspace);
        }
        sched::sleep_ms(500);
    };
    let desktop = proc::spawn_path("/bin/desktop", &["desktop"]).expect("test: /bin/desktop");
    sched::sleep_ms(1500);
    // 1. The "Cauta" button, next to Start on the bar.
    let (_, h) = ui::screen_size().expect("test: fara ecran");
    let (cx, cy) = ui::cursor().expect("test: serverul grafic nu merge");
    let (x, y) = (4 + 84 + 6 + 40, h - 16);
    push_mouse(MouseEvent { dx: (x as isize - cx as isize) as i16, dy: (y as isize - cy as isize) as i16, buttons: 0 });
    push_mouse(MouseEvent { dx: 0, dy: 0, buttons: 1 });
    push_mouse(MouseEvent { dx: 0, dy: 0, buttons: 0 });
    wait_for("butonul Cauta nu deschide lansatorul", &|| top_named("lansator").is_some());
    let launcher = top_named("lansator").unwrap_or(0);
    sched::sleep_ms(300);
    for word in ["fis", "proces", "setari", "stick", "zzz", "despre", "kronos"] {
        typed(word);
        clear();
    }
    typed("jurnal");
    serial_println!("LANSATOR: captura");
    sched::sleep_ms(1500); // the harness saves the screen now
    push_key(Key::Enter);
    assert!(proc::wait(launcher) == 0, "test lansator: lansatorul nu a iesit cu 0 dupa Enter");
    wait_for("Enter nu porneste Jurnale", &|| top_named("jurnale").is_some());
    let logs = top_named("jurnale").unwrap_or(0);
    proc::kill(logs);
    proc::wait(logs);
    sched::sleep_ms(500);
    // 2. A letter typed on the desktop opens the launcher with it.
    push_key(Key::Char('m'));
    wait_for("o litera pe desktop nu deschide lansatorul", &|| top_named("lansator").is_some());
    let launcher = top_named("lansator").unwrap_or(0);
    sched::sleep_ms(500);
    push_key(Key::Escape);
    assert!(proc::wait(launcher) == 0, "test lansator: Esc nu inchide lansatorul");
    assert!(proc::running(desktop), "test lansator: desktopul s-a oprit");
    proc::kill(desktop);
    proc::wait(desktop);
    serial_println!("test: lansator OK");
}

/// P6-TUF-13, scenario `setari`: the settings' search finds rows in every panel (by name, by key words, two words),
/// Enter goes to the first hit's panel, a row's "Deschide" starts its program, Escape clears and then closes.
#[cfg(feature = "test-setari")]
fn test_settings_search() {
    use drivers::keyboard::{Key, push_key};
    use input::{MouseEvent, push_mouse};
    let wait_for = |what: &str, ok: &dyn Fn() -> bool| {
        let deadline = arch::x86_64::apic::ticks() + 10 * arch::x86_64::apic::HZ;
        while !ok() {
            assert!(arch::x86_64::apic::ticks() < deadline, "test setari: {}", what);
            sched::sleep_ms(50);
        }
    };
    let typed = |s: &str| {
        for c in s.chars() {
            push_key(Key::Char(c));
            sched::sleep_ms(120);
        }
        sched::sleep_ms(300);
    };
    let key = |k: Key| {
        push_key(k);
        sched::sleep_ms(400);
    };
    let top_named = |name: &str| -> Option<u64> {
        let (owner, _) = ui::top_window()?;
        proc::list().into_iter().find(|(id, n)| *id == owner && n == name).map(|(id, _)| id)
    };
    let settings = proc::spawn_path("/bin/settings", &["settings"]).expect("test: settings");
    wait_for("setarile nu pornesc", &|| top_named("settings").is_some());
    sched::sleep_ms(300);
    for word in ["wifi", "cos", "ora", "zzz"] {
        typed(word);
        key(Key::Escape); // clears the search
    }
    typed("versiune veche");
    serial_println!("SETARI: captura");
    sched::sleep_ms(1500); // the harness saves the screen now
    key(Key::Enter);
    // The panel "Sistem": row 2 = "Despre sistem", its "Deschide" button at x 600..704.
    let (_, (sx, sy)) = ui::top_window().expect("test: fara fereastra");
    let (cx, cy) = ui::cursor().expect("test: serverul grafic nu merge");
    let (x, y) = (sx + 650, sy + 80 + 2 * 50 + 19);
    push_mouse(MouseEvent { dx: (x as isize - cx as isize) as i16, dy: (y as isize - cy as isize) as i16, buttons: 0 });
    push_mouse(MouseEvent { dx: 0, dy: 0, buttons: 1 });
    push_mouse(MouseEvent { dx: 0, dy: 0, buttons: 0 });
    wait_for("Deschide nu porneste Despre sistem", &|| top_named("despre").is_some());
    let about = top_named("despre").unwrap_or(0);
    proc::kill(about);
    proc::wait(about);
    sched::sleep_ms(500);
    wait_for("setarile nu revin deasupra", &|| top_named("settings").is_some());
    key(Key::Escape);
    assert!(proc::wait(settings) == 0, "test setari: Esc nu inchide setarile");
    serial_println!("test: setari cu cautare OK");
}

/// P6-TUF-14, scenario `harta`: the free space of the test disk (counted in the FAT) and the map of
/// `/disk/harta` (tests/disk/harta: 4 files, 2 folders, 20350 bytes): the totals, going into the largest folder and back,
/// into the second one, and Files opened on it.
#[cfg(feature = "test-harta")]
fn test_disk_map() {
    use drivers::keyboard::{Key, push_key};
    let wait_for = |what: &str, ok: &dyn Fn() -> bool| {
        let deadline = arch::x86_64::apic::ticks() + 15 * arch::x86_64::apic::HZ;
        while !ok() {
            assert!(arch::x86_64::apic::ticks() < deadline, "test harta: {}", what);
            sched::sleep_ms(50);
        }
    };
    let key = |k: Key| {
        push_key(k);
        sched::sleep_ms(500);
    };
    let top_named = |name: &str| -> Option<u64> {
        let (owner, _) = ui::top_window()?;
        proc::list().into_iter().find(|(id, n)| *id == owner && n == name).map(|(id, _)| id)
    };
    let (total, free) = fs::space("/disk").expect("test: /disk").expect("test: /disk fara marime");
    assert!(free > 0 && free < total, "test harta: spatiul /disk: total {}, liber {}", total, free);
    serial_println!("test: harta: /disk are {} octeti liberi din {}", free, total);
    assert!(fs::space("/").expect("test: /").is_none(), "test harta: radacina din memorie are marime");
    let map = proc::spawn_path("/bin/harta", &["harta", "/disk/harta"]).expect("test: /bin/harta");
    wait_for("harta nu porneste", &|| top_named("harta").is_some());
    sched::sleep_ms(1000);
    serial_println!("HARTA: captura");
    sched::sleep_ms(1500); // the harness saves the screen now
    key(Key::Enter); // the largest: mare/
    key(Key::Backspace);
    key(Key::Down);
    key(Key::Enter); // mic/
    key(Key::Char('f'));
    wait_for("f nu deschide Files", &|| top_named("files").is_some());
    let files = top_named("files").unwrap_or(0);
    proc::kill(files);
    proc::wait(files);
    sched::sleep_ms(500);
    wait_for("harta nu revine deasupra", &|| top_named("harta").is_some());
    key(Key::Escape);
    assert!(proc::wait(map) == 0, "test harta: Esc nu inchide harta");
    serial_println!("test: harta discului OK");
}

/// P6-TUF-15, scenario `imagini`: the viewer on tests/disk/imagini/poze (a PNG, a 4:2:0 JPEG, a grey JPEG, a 24-bit BMP
/// and a text file): each picture's size, kind and pixel checksum (the same as the decoders give on the host, where they
/// were compared with another decoder), next / previous, rotation, zoom, and a file that is not a picture.
#[cfg(feature = "test-imagini")]
fn test_image_viewer() {
    use drivers::keyboard::{Key, push_key};
    let wait_for = |what: &str, ok: &dyn Fn() -> bool| {
        let deadline = arch::x86_64::apic::ticks() + 15 * arch::x86_64::apic::HZ;
        while !ok() {
            assert!(arch::x86_64::apic::ticks() < deadline, "test imagini: {}", what);
            sched::sleep_ms(50);
        }
    };
    let key = |k: Key| {
        push_key(k);
        sched::sleep_ms(700);
    };
    let top_named = |name: &str| -> Option<u64> {
        let (owner, _) = ui::top_window()?;
        proc::list().into_iter().find(|(id, n)| *id == owner && n == name).map(|(id, _)| id)
    };
    let viewer = proc::spawn_path("/bin/imagini", &["imagini", "/disk/poze/a-peisaj.png"]).expect("test: /bin/imagini");
    wait_for("vizualizatorul nu porneste", &|| top_named("imagini").is_some());
    sched::sleep_ms(1000);
    key(Key::Char('n')); // b-color.jpg
    key(Key::Char('n')); // c-gri.jpg
    key(Key::Char('n')); // d-tablou.bmp
    key(Key::Char('n')); // back to a-peisaj.png (the text file is not a picture)
    key(Key::Char('p')); // d-tablou.bmp
    key(Key::Char('n')); // a-peisaj.png
    key(Key::Char('r'));
    key(Key::Char('+'));
    key(Key::Char('+'));
    key(Key::Right);
    serial_println!("IMAGINI: captura");
    sched::sleep_ms(1500); // the harness saves the screen now
    key(Key::Escape);
    assert!(proc::wait(viewer) == 0, "test imagini: Esc nu inchide vizualizatorul");
    let text = proc::spawn_path("/bin/imagini", &["imagini", "/disk/poze/e-text.txt"]).expect("test: /bin/imagini");
    wait_for("vizualizatorul nu porneste a doua oara", &|| top_named("imagini").is_some());
    sched::sleep_ms(500);
    key(Key::Escape);
    assert!(proc::wait(text) == 0, "test imagini: al doilea vizualizator nu iese cu 0");
    serial_println!("test: vizualizatorul de imagini OK");
}

/// P6-TUF-16, scenario `arhive`: on tests/disk/arhive/arhive: a ZIP made by Python and a .tgz in the GNU format are
/// listed and unpacked (the files equal the sources byte for byte), a hostile ZIP cannot write outside its folder, the
/// OS packs the sources into .zip and .tar.gz and unpacks them again, never over an existing file, and the window
/// unpacks with Enter. tools/after-arhive.sh then reads the OS's archives with Python.
#[cfg(feature = "test-arhive")]
fn test_archives() {
    use drivers::keyboard::{Key, push_key};
    let run = |args: &[&str]| -> i64 {
        let id = proc::spawn_path("/bin/arhive", args).expect("test: /bin/arhive");
        proc::wait(id)
    };
    let same = |a: &str, b: &str| {
        let (x, y) = (fs::read_all(a).unwrap_or_default(), fs::read_all(b).unwrap_or_default());
        assert!(!x.is_empty() && x == y, "test arhive: {} difera de {}", a, b);
    };
    let src = "/disk/arhive/sursa";
    assert!(run(&["arhive", "lista", "/disk/arhive/py.zip"]) == 0, "test arhive: lista py.zip");
    assert!(run(&["arhive", "scoate", "/disk/arhive/py.zip"]) == 0, "test arhive: scoate py.zip");
    same("/disk/arhive/py/sursa/a.txt", &alloc::format!("{}/a.txt", src));
    same("/disk/arhive/py/sursa/sub/b.bin", &alloc::format!("{}/sub/b.bin", src));
    assert!(run(&["arhive", "scoate", "/disk/arhive/gnu.tgz", "/disk/arhive/din-tgz"]) == 0, "test arhive: scoate gnu.tgz");
    same("/disk/arhive/din-tgz/sursa/sub/b.bin", &alloc::format!("{}/sub/b.bin", src));
    assert!(run(&["arhive", "scoate", "/disk/arhive/rau.zip"]) == 0, "test arhive: scoate rau.zip");
    assert!(fs::kind("/disk/iesit.txt").is_err() && fs::kind("/disk/arhive/iesit.txt").is_err(), "test arhive: rau.zip a scris afara");
    assert!(fs::kind("/disk/arhive/rau/bun.txt").is_ok(), "test arhive: rau.zip: bun.txt lipseste");
    serial_println!("test: arhive: citite si scoase (ZIP Python, TGZ GNU), cea rea nu iese din dosar");
    assert!(run(&["arhive", "fa", "/disk/arhive/nou.zip", src]) == 0, "test arhive: fa nou.zip");
    assert!(run(&["arhive", "fa", "/disk/arhive/nou.tar.gz", src]) == 0, "test arhive: fa nou.tar.gz");
    assert!(run(&["arhive", "fa", "/disk/arhive/nou.zip", src]) == 1, "test arhive: a scris peste nou.zip");
    assert!(run(&["arhive", "scoate", "/disk/arhive/nou.zip", "/disk/arhive/inapoi-zip"]) == 0, "test arhive: scoate nou.zip");
    assert!(run(&["arhive", "scoate", "/disk/arhive/nou.tar.gz", "/disk/arhive/inapoi-tgz"]) == 0, "test arhive: scoate nou.tar.gz");
    for back in ["inapoi-zip", "inapoi-tgz"] {
        same(&alloc::format!("/disk/arhive/{}/sursa/a.txt", back), &alloc::format!("{}/a.txt", src));
        same(&alloc::format!("/disk/arhive/{}/sursa/sub/b.bin", back), &alloc::format!("{}/sub/b.bin", src));
    }
    assert!(run(&["arhive", "scoate", "/disk/arhive/nou.zip", "/disk/arhive/inapoi-zip"]) == 1, "test arhive: a scos peste un dosar existent");
    serial_println!("test: arhive: facute si scoase inapoi, identice; nimic scris peste ce exista");
    // The window: Enter unpacks into gnu/ (the default folder).
    let win = proc::spawn_path("/bin/arhive", &["arhive", "/disk/arhive/gnu.tgz"]).expect("test: /bin/arhive");
    let deadline = arch::x86_64::apic::ticks() + 10 * arch::x86_64::apic::HZ;
    while !ui::top_window().is_some_and(|(o, _)| o == win) {
        assert!(arch::x86_64::apic::ticks() < deadline, "test arhive: fereastra nu porneste");
        sched::sleep_ms(50);
    }
    sched::sleep_ms(500);
    push_key(Key::Enter);
    sched::sleep_ms(1500);
    serial_println!("ARHIVE: captura");
    sched::sleep_ms(1500); // the harness saves the screen now
    push_key(Key::Escape);
    assert!(proc::wait(win) == 0, "test arhive: fereastra nu iese cu 0");
    same("/disk/arhive/gnu/sursa/a.txt", &alloc::format!("{}/a.txt", src));
    fs::flush("/disk").expect("test: golirea discului");
    serial_println!("test: arhive OK");
}

/// P6-TUF-17, scenario `calculator`: the calculator from the terminal (arithmetic, scientific functions, unit
/// conversions, errors with exit code 1), then the window: an expression typed with the keys, Enter, `ans`.
#[cfg(feature = "test-calculator")]
fn test_calculator() {
    use drivers::keyboard::{Key, push_key};
    let run = |args: &[&str]| -> i64 {
        let id = proc::spawn_path("/bin/calculator", args).expect("test: /bin/calculator");
        proc::wait(id)
    };
    for (e, code) in [
        ("2+3*4", 0),
        ("(1+2)^2^2 - 7 mod 4", 0),
        ("sin 30 + cos(60)", 0),
        ("sqrt(2)", 0),
        ("10!", 0),
        ("2pi", 0),
        ("50% * 80", 0),
        ("log 1000 + ln e", 0),
        ("5 km in mi", 0),
        ("100 c in f", 0),
        ("1 gib in mb", 0),
        ("1/0", 1),
        ("2+", 1),
        ("3 kg in m", 1),
    ] {
        assert!(run(&["calculator", e]) == code, "test calculator: {} nu iese cu {}", e, code);
    }
    serial_println!("test: calculator din terminal OK");
    let win = proc::spawn_path("/bin/calculator", &["calculator"]).expect("test: /bin/calculator");
    let deadline = arch::x86_64::apic::ticks() + 10 * arch::x86_64::apic::HZ;
    while !ui::top_window().is_some_and(|(o, _)| o == win) {
        assert!(arch::x86_64::apic::ticks() < deadline, "test calculator: fereastra nu porneste");
        sched::sleep_ms(50);
    }
    sched::sleep_ms(500);
    let typed = |s: &str| {
        for c in s.chars() {
            push_key(Key::Char(c));
            sched::sleep_ms(30);
        }
        push_key(Key::Enter);
        sched::sleep_ms(300);
    };
    typed("2^10+sqrt(16)");
    typed("ans/4");
    typed("12 in in cm");
    typed("sin(");
    for c in "7".chars() {
        push_key(Key::Char(c));
    }
    sched::sleep_ms(1000);
    serial_println!("CALCULATOR: captura");
    sched::sleep_ms(1500); // the harness saves the screen now
    push_key(Key::Escape);
    sched::sleep_ms(200);
    push_key(Key::Escape);
    assert!(proc::wait(win) == 0, "test calculator: fereastra nu iese cu 0");
    serial_println!("test: calculator OK");
}

/// P6-TUF-18, scenario `captura`: with the calculator open, `captura ecran` and `captura fereastra` save PNG pictures
/// (the second is the calculator's window, frame included), a name that exists is refused, two pictures without a name
/// get the numbers 001 and 002, and the window takes the screen with the key `e` while it stays open itself.
/// tools/after-captura.sh then reads the pictures with Python: sizes, and the window equals its place in the screen.
#[cfg(feature = "test-captura")]
fn test_screenshot() {
    use drivers::keyboard::{Key, push_key};
    let wait_top = |id: u64, what: &str| {
        let deadline = arch::x86_64::apic::ticks() + 10 * arch::x86_64::apic::HZ;
        while !ui::top_window().is_some_and(|(o, _)| o == id) {
            assert!(arch::x86_64::apic::ticks() < deadline, "test captura: {} nu porneste", what);
            sched::sleep_ms(50);
        }
    };
    let run = |args: &[&str]| -> i64 {
        let id = proc::spawn_path("/bin/captura", args).expect("test: /bin/captura");
        proc::wait(id)
    };
    assert!(run(&["captura", "ecran", "/disk/fara-ecran.png"]) == 1, "test captura: fara ecran grafic nu iese cu 1");
    let calc = proc::spawn_path("/bin/calculator", &["calculator"]).expect("test: /bin/calculator");
    wait_top(calc, "calculatorul");
    sched::sleep_ms(500);
    for c in "6*7".chars() {
        push_key(Key::Char(c));
    }
    push_key(Key::Enter);
    sched::sleep_ms(800);
    let _ = fs::create("/disk/capturi", fs::Kind::Dir);
    assert!(run(&["captura", "ecran", "/disk/capturi/ecran.png"]) == 0, "test captura: ecran");
    assert!(run(&["captura", "fereastra", "/disk/capturi/fereastra.png"]) == 0, "test captura: fereastra");
    assert!(run(&["captura", "ecran", "/disk/capturi/ecran.png"]) == 1, "test captura: a scris peste ecran.png");
    assert!(run(&["captura", "ecran"]) == 0 && run(&["captura", "fereastra"]) == 0, "test captura: fara nume");
    for p in ["/disk/capturi/captura-001.png", "/disk/capturi/captura-002.png"] {
        assert!(fs::read_all(p).is_ok_and(|d| d.starts_with(b"\x89PNG")), "test captura: {} lipseste", p);
    }
    let (cx, cy) = ui::window_of(calc).expect("test: fereastra calculatorului");
    let at = alloc::format!("{} {}\n", cx - 1, cy - 22); // the frame's corner: 1 pixel border, 22 pixels of title bar
    fs::create("/disk/capturi/locul.txt", fs::Kind::File).expect("test: locul.txt");
    fs::write("/disk/capturi/locul.txt", 0, at.as_bytes()).expect("test: locul.txt");
    serial_println!("test: captura din terminal OK (fereastra la {})", at.trim());
    let win = proc::spawn_path("/bin/captura", &["captura"]).expect("test: /bin/captura");
    wait_top(win, "fereastra capturii");
    sched::sleep_ms(500);
    push_key(Key::Char('e'));
    let deadline = arch::x86_64::apic::ticks() + 30 * arch::x86_64::apic::HZ;
    while fs::kind("/disk/capturi/captura-003.png").is_err() {
        assert!(arch::x86_64::apic::ticks() < deadline, "test captura: fereastra nu a salvat");
        sched::sleep_ms(100);
    }
    sched::sleep_ms(1500);
    serial_println!("CAPTURA: captura");
    sched::sleep_ms(1500); // the harness saves the screen now
    push_key(Key::Escape);
    assert!(proc::wait(win) == 0, "test captura: fereastra nu iese cu 0");
    proc::kill(calc);
    let _ = proc::wait(calc);
    fs::flush("/disk").expect("test: golirea discului");
    serial_println!("test: captura OK");
}

/// P6-TUF-19, scenario `notite`: notes from the terminal (a new one, two tasks, one ticked, an error for a task that does
/// not exist), then the window: Ctrl+N, a title, a line of text, a check list typed with Enter / Ctrl+T (Enter on an empty
/// item ends the list), Ctrl+S; the file holds exactly that Markdown. Ctrl+D twice moves the note to notite/sterse.
#[cfg(feature = "test-notite")]
fn test_notes() {
    use drivers::keyboard::{Key, push_key};
    let run = |args: &[&str]| -> i64 {
        let id = proc::spawn_path("/bin/notite", args).expect("test: /bin/notite");
        proc::wait(id)
    };
    let text = |p: &str| alloc::string::String::from_utf8(fs::read_all(p).unwrap_or_default()).unwrap_or_default();
    assert!(run(&["notite", "noua", "Cumparaturi"]) == 0, "test notite: noua");
    assert!(run(&["notite", "sarcina", "1", "lapte"]) == 0 && run(&["notite", "sarcina", "1", "paine", "neagra"]) == 0, "test notite: sarcina");
    assert!(run(&["notite", "bifeaza", "1", "2"]) == 0, "test notite: bifeaza");
    assert!(run(&["notite", "bifeaza", "1", "3"]) == 1, "test notite: a 3-a sarcina nu exista");
    assert!(run(&["notite", "lista"]) == 0 && run(&["notite", "arata", "1"]) == 0, "test notite: lista / arata");
    assert!(text("/disk/notite/nota-001.md") == "# Cumparaturi\n- [ ] lapte\n- [x] paine neagra\n", "test notite: nota-001.md");
    serial_println!("test: notite din terminal OK");
    let win = proc::spawn_path("/bin/notite", &["notite"]).expect("test: /bin/notite");
    let deadline = arch::x86_64::apic::ticks() + 10 * arch::x86_64::apic::HZ;
    while !ui::top_window().is_some_and(|(o, _)| o == win) {
        assert!(arch::x86_64::apic::ticks() < deadline, "test notite: fereastra nu porneste");
        sched::sleep_ms(50);
    }
    sched::sleep_ms(500);
    let keys = |s: &str| {
        for c in s.chars() {
            push_key(match c {
                '\n' => Key::Enter,
                '\u{8}' => Key::Backspace,
                c => Key::Char(c),
            });
            sched::sleep_ms(20);
        }
        sched::sleep_ms(200);
    };
    let ctrl = |c: char| {
        push_key(Key::Ctrl(c));
        sched::sleep_ms(300);
    };
    ctrl('n');
    keys("Idei\ntext liber\n");
    ctrl('t');
    keys("de facut\n\n\u{8}\n");
    keys("gata");
    ctrl('t');
    ctrl('s');
    sched::sleep_ms(500);
    let want = "# Idei\ntext liber\n- [ ] de facut\n- [x] gata\n";
    let got = text("/disk/notite/nota-002.md");
    assert!(got == want, "test notite: nota-002.md = {:?}", got);
    serial_println!("NOTITE: captura");
    sched::sleep_ms(1500); // the harness saves the screen now
    ctrl('d');
    ctrl('d');
    sched::sleep_ms(300);
    assert!(fs::kind("/disk/notite/nota-002.md").is_err() && text("/disk/notite/sterse/nota-002.md") == want, "test notite: Ctrl+D nu a mutat nota");
    push_key(Key::Escape);
    assert!(proc::wait(win) == 0, "test notite: fereastra nu iese cu 0");
    fs::flush("/disk").expect("test: golirea discului");
    serial_println!("test: notite OK");
}

/// P6-TUF-20, scenario `editor2`: the editor with two files in tabs: replace all (Ctrl+H, Ctrl+A), go to a line (Ctrl+G),
/// find (Ctrl+F) with the matches marked, save; the next tab (Ctrl+T), open a third file (Ctrl+O), close it (Ctrl+W),
/// a new tab saved under a name (Ctrl+N, Ctrl+S); every file on the disk holds exactly what was typed.
#[cfg(feature = "test-editor2")]
fn test_editor_tabs() {
    use drivers::keyboard::{Key, push_key};
    let text = |p: &str| alloc::string::String::from_utf8(fs::read_all(p).unwrap_or_default()).unwrap_or_default();
    let orig_a = text("/disk/cod/a.rs");
    let orig_b = text("/disk/cod/b.md");
    assert!(!orig_a.is_empty() && !orig_b.is_empty(), "test editor2: fisierele de proba lipsesc");
    let ed = proc::spawn_path("/bin/editor", &["editor", "/disk/cod/a.rs", "/disk/cod/b.md"]).expect("test: /bin/editor");
    let deadline = arch::x86_64::apic::ticks() + 10 * arch::x86_64::apic::HZ;
    while !ui::top_window().is_some_and(|(o, _)| o == ed) {
        assert!(arch::x86_64::apic::ticks() < deadline, "test editor2: fereastra nu porneste");
        sched::sleep_ms(50);
    }
    sched::sleep_ms(500);
    let keys = |s: &str| {
        for c in s.chars() {
            push_key(if c == '\n' { Key::Enter } else { Key::Char(c) });
            sched::sleep_ms(20);
        }
        sched::sleep_ms(200);
    };
    let ctrl = |c: char| {
        push_key(Key::Ctrl(c));
        sched::sleep_ms(300);
    };
    ctrl('h');
    keys("vechi\nnou");
    ctrl('a');
    ctrl('g');
    keys("2\n");
    push_key(Key::End);
    keys(" // ok");
    ctrl('s');
    let want_a = orig_a.replace("vechi", "nou").replacen("use core::fmt;", "use core::fmt; // ok", 1);
    assert!(text("/disk/cod/a.rs") == want_a, "test editor2: a.rs = {:?}", text("/disk/cod/a.rs"));
    ctrl('f');
    keys("Punct\n");
    sched::sleep_ms(800);
    serial_println!("EDITOR2: captura");
    sched::sleep_ms(1500); // the harness saves the screen now
    push_key(Key::Escape);
    sched::sleep_ms(200);
    ctrl('t');
    ctrl('g');
    keys("99\n");
    keys("gata");
    ctrl('s');
    assert!(text("/disk/cod/b.md") == alloc::format!("{}gata", orig_b), "test editor2: b.md = {:?}", text("/disk/cod/b.md"));
    ctrl('o');
    keys("c.txt\nalt fisier");
    ctrl('s');
    assert!(text("/disk/cod/c.txt") == "alt fisier", "test editor2: c.txt");
    // P6-462 (PLAN-OS 2.7 b): Ctrl+C puts the current line in the system's copy memory; Ctrl+V pastes what is there
    // (here what the remote control's `lipeste` would put).
    ctrl('c');
    assert!(ui::clip::get() == b"alt fisier\n", "test editor2: Ctrl+C: {:?}", ui::clip::get());
    ctrl('w');
    ctrl('n');
    keys("x");
    ui::clip::set("de pe telefon".as_bytes()).expect("test editor2: memoria de copiere");
    ctrl('v');
    ctrl('s');
    keys("/disk/cod/d.txt\n");
    sched::sleep_ms(300);
    assert!(text("/disk/cod/d.txt") == "xde pe telefon", "test editor2: d.txt = {:?}", text("/disk/cod/d.txt"));
    ctrl('q');
    assert!(proc::wait(ed) == 0, "test editor2: editorul nu iese cu 0");
    fs::flush("/disk").expect("test: golirea discului");
    serial_println!("test: editor2 OK");
}

/// P6-TUF-94 (PLAN 4.2), scenario `editor-cod`: the editor on a small Python project: the file tree (Ctrl+B) opens a
/// folder and a file in it, the project search (Ctrl+E) finds a name in every file and Enter goes to a place in
/// another tab, Ctrl+D shows the changes against the saved file (a changed and an added line), saving makes them none.
#[cfg(feature = "test-editor-cod")]
fn test_editor_code() {
    use drivers::keyboard::{Key, push_key};
    let text = |p: &str| alloc::string::String::from_utf8(fs::read_all(p).unwrap_or_default()).unwrap_or_default();
    let orig = text("/disk/proiect/src/main.py");
    assert!(!orig.is_empty(), "test editor-cod: proiectul de proba lipseste");
    let ed = proc::spawn_path("/bin/editor", &["editor", "/disk/proiect/src/main.py"]).expect("test: /bin/editor");
    let deadline = arch::x86_64::apic::ticks() + 10 * arch::x86_64::apic::HZ;
    while !ui::top_window().is_some_and(|(o, _)| o == ed) {
        assert!(arch::x86_64::apic::ticks() < deadline, "test editor-cod: fereastra nu porneste");
        sched::sleep_ms(50);
    }
    sched::sleep_ms(500);
    let key = |k: Key| {
        push_key(k);
        sched::sleep_ms(150);
    };
    let keys = |s: &str| {
        for c in s.chars() {
            push_key(if c == '\n' { Key::Enter } else { Key::Char(c) });
            sched::sleep_ms(20);
        }
        sched::sleep_ms(300);
    };
    let ctrl = |c: char| {
        push_key(Key::Ctrl(c));
        sched::sleep_ms(400);
    };
    // The tree: docs/, src/, README.md, pyproject.toml; src/ opened, then src/util.py.
    ctrl('b');
    key(Key::Down);
    key(Key::Right);
    key(Key::Down);
    key(Key::Down);
    key(Key::Enter);
    // The search: 5 places in 3 of the 5 files; the second result is src/main.py line 2 (the first tab).
    ctrl('e');
    keys("calculeaza\n");
    sched::sleep_ms(500);
    key(Key::Down);
    key(Key::Enter);
    // Line 2 changed, a line added after line 4: +2 -1.
    key(Key::End);
    keys(" # nou");
    ctrl('g');
    keys("4\n");
    key(Key::End);
    keys("\nx0 = 0"); // P6-TUF-119: the 4 spaces after `def main():` come by themselves
    ctrl('d');
    sched::sleep_ms(800);
    serial_println!("EDITOR-COD: captura");
    sched::sleep_ms(1500); // the harness saves the screen now
    key(Key::Escape);
    ctrl('s');
    let want = orig.replacen("from util import calculeaza", "from util import calculeaza # nou", 1).replacen("def main():", "def main():\n    x0 = 0", 1);
    assert!(text("/disk/proiect/src/main.py") == want, "test editor-cod: main.py = {:?}", text("/disk/proiect/src/main.py"));
    ctrl('d');
    key(Key::Escape);
    ctrl('q');
    assert!(proc::wait(ed) == 0, "test editor-cod: editorul nu iese cu 0");
    fs::flush("/disk").expect("test: golirea discului");
    serial_println!("test: editor-cod OK");
}

/// P6-TUF-119, scenario `editor-anulare`: the editor's second lot: Enter keeps the indent (4 more after `{`), a `}`
/// typed on an empty line goes back to its `{`; Ctrl+A + Ctrl+C copies all the text, typing over the selection replaces
/// it and Ctrl+Z twice brings it back (unchanged again: one Ctrl+Q is enough); Ctrl+K + Down selects lines, Tab and
/// Ctrl+U indent them, Ctrl+X cuts them, Ctrl+V pastes them elsewhere; Ctrl+Z four times gives the saved text back.
#[cfg(feature = "test-editor-anulare")]
fn test_editor_undo() {
    use drivers::keyboard::{Key, push_key};
    let text = |p: &str| alloc::string::String::from_utf8(fs::read_all(p).unwrap_or_default()).unwrap_or_default();
    assert!(text("/disk/cod/a.rs") == "fn main() {\n    let x = 1;\n}\n", "test editor-anulare: a.rs lipseste");
    let ed = proc::spawn_path("/bin/editor", &["editor", "/disk/cod/a.rs", "/disk/cod/Cargo.toml"]).expect("test: /bin/editor");
    let deadline = arch::x86_64::apic::ticks() + 10 * arch::x86_64::apic::HZ;
    while !ui::top_window().is_some_and(|(o, _)| o == ed) {
        assert!(arch::x86_64::apic::ticks() < deadline, "test editor-anulare: fereastra nu porneste");
        sched::sleep_ms(50);
    }
    sched::sleep_ms(500);
    let key = |k: Key| {
        push_key(k);
        sched::sleep_ms(150);
    };
    let keys = |s: &str| {
        for c in s.chars() {
            push_key(if c == '\n' { Key::Enter } else { Key::Char(c) });
            sched::sleep_ms(20);
        }
        sched::sleep_ms(300);
    };
    let ctrl = |c: char| {
        push_key(Key::Ctrl(c));
        sched::sleep_ms(400);
    };
    // The indent: only the letters are typed, the spaces come by themselves.
    ctrl('g');
    keys("2\n");
    key(Key::End);
    keys("\nif x {\ny()\n}");
    ctrl('s');
    let typed = "fn main() {\n    let x = 1;\n    if x {\n        y()\n    }\n}\n";
    assert!(text("/disk/cod/a.rs") == typed, "test editor-anulare: indentarea: {:?}", text("/disk/cod/a.rs"));
    // All of it copied, replaced by one letter, then brought back.
    ctrl('a');
    ctrl('c');
    assert!(ui::clip::get() == typed.as_bytes(), "test editor-anulare: Ctrl+A Ctrl+C: {:?}", ui::clip::get());
    keys("z");
    ctrl('z');
    ctrl('z');
    ctrl('s');
    assert!(text("/disk/cod/a.rs") == typed, "test editor-anulare: dupa Ctrl+Z: {:?}", text("/disk/cod/a.rs"));
    // Lines 3-5 selected, indented and back, cut, pasted before line 2.
    ctrl('g');
    keys("3\n");
    ctrl('k');
    key(Key::Down);
    key(Key::Down);
    key(Key::Down);
    key(Key::Tab);
    ctrl('s');
    assert!(text("/disk/cod/a.rs") == typed.replace("    if x {\n        y()\n    }", "        if x {\n            y()\n        }"), "test editor-anulare: Tab: {:?}", text("/disk/cod/a.rs"));
    ctrl('u');
    ctrl('x');
    ctrl('g');
    keys("2\n");
    ctrl('v');
    // The picture: a selection from the end of line 2 and the pair of the bracket at the cursor.
    ctrl('g');
    keys("2\n");
    key(Key::End);
    ctrl('k');
    key(Key::Down);
    serial_println!("EDITOR-ANULARE: captura");
    sched::sleep_ms(1500); // the harness saves the screen now
    key(Key::Escape);
    ctrl('s');
    let moved = "fn main() {\n    if x {\n        y()\n    }\n    let x = 1;\n}\n";
    assert!(text("/disk/cod/a.rs") == moved, "test editor-anulare: taiat si lipit: {:?}", text("/disk/cod/a.rs"));
    for _ in 0..4 {
        ctrl('z');
    }
    ctrl('s');
    assert!(text("/disk/cod/a.rs") == typed, "test editor-anulare: dupa 4 x Ctrl+Z: {:?}", text("/disk/cod/a.rs"));
    // The TOML tab is drawn with its colours (the editor must still be alive after it).
    ctrl('t');
    ctrl('t');
    // Saved and nothing changed since: one Ctrl+Q closes.
    ctrl('q');
    assert!(proc::wait(ed) == 0, "test editor-anulare: editorul nu iese cu 0");
    fs::flush("/disk").expect("test: golirea discului");
    serial_println!("test: editor-anulare OK");
}

/// P6-TUF-21, scenario `terminal2`: the terminal with two tabs (each its own shell), the history kept on the disk from an
/// earlier session: Ctrl+R finds and runs an old command in the second tab, Up Up brings back a command typed in the first
/// tab, Ctrl+J goes back, Ctrl+W closes a tab, `exit` the last one; the history file holds every command, in order.
#[cfg(feature = "test-terminal2")]
fn test_terminal_tabs() {
    use drivers::keyboard::{Key, push_key};
    let threads_before = sched::alive();
    let app = proc::spawn_path("/bin/terminal", &["terminal"]).expect("test: /bin/terminal");
    let deadline = arch::x86_64::apic::ticks() + 10 * arch::x86_64::apic::HZ;
    while !ui::top_window().is_some_and(|(o, _)| o == app) {
        assert!(arch::x86_64::apic::ticks() < deadline, "test terminal2: fereastra nu porneste");
        sched::sleep_ms(50);
    }
    sched::sleep_ms(500);
    let keys = |s: &str| {
        for c in s.chars() {
            push_key(if c == '\n' { Key::Enter } else { Key::Char(c) });
            sched::sleep_ms(20);
        }
        sched::sleep_ms(600);
    };
    let key = |k: Key| {
        push_key(k);
        sched::sleep_ms(400);
    };
    keys("mem\n");
    key(Key::Ctrl('t'));
    key(Key::Ctrl('r'));
    keys("conf\n");
    key(Key::Up);
    key(Key::Up);
    keys("\n");
    key(Key::Ctrl('j'));
    keys("uptime\n");
    key(Key::Ctrl('r'));
    keys("me");
    sched::sleep_ms(500);
    serial_println!("TERMINAL2: captura");
    sched::sleep_ms(1500); // the harness saves the screen now
    key(Key::Escape);
    key(Key::Ctrl('k'));
    key(Key::Ctrl('w'));
    sched::sleep_ms(500);
    keys("exit\n");
    assert!(proc::wait(app) == 0, "test terminal2: terminalul nu iese cu 0");
    let deadline = arch::x86_64::apic::ticks() + 5 * arch::x86_64::apic::HZ;
    while sched::alive() > threads_before {
        assert!(arch::x86_64::apic::ticks() < deadline, "test terminal2: shell-urile nu s-au oprit");
        sched::sleep_ms(10);
    }
    let h = alloc::string::String::from_utf8(fs::read_all("/disk/config/istoric-terminal.txt").unwrap_or_default()).unwrap_or_default();
    assert!(h == "ls /disk/config\nuptime\nmem\nls /disk/config\nmem\nuptime\nexit\n", "test terminal2: istoricul = {:?}", h);
    serial_println!("test: terminal2 OK");
}

/// P6-TUF-22, scenario `ceas`: the calendar as text (December, April and May 2026 with their legal holidays, Orthodox
/// Easter of three years), alarms from the terminal (one wrong hour refused), the network time from the SNTP test server
/// (read only), then the window with an alarm set for this very minute: it rings, Esc stops it, Esc closes.
#[cfg(feature = "test-ceas")]
fn test_clock() {
    use drivers::keyboard::{Key, push_key};
    let run = |args: &[&str]| -> i64 {
        let id = proc::spawn_path("/bin/ceas", args).expect("test: /bin/ceas");
        proc::wait(id)
    };
    for m in ["2026-12", "2026-04", "2026-05"] {
        assert!(run(&["ceas", "calendar", m]) == 0, "test ceas: calendar {}", m);
    }
    for y in ["2025", "2026", "2027"] {
        assert!(run(&["ceas", "paste", y]) == 0, "test ceas: paste {}", y);
    }
    assert!(run(&["ceas", "calendar", "2026-13"]) == 1, "test ceas: luna 13 nu iese cu 1");
    assert!(run(&["ceas", "alarma", "07:30", "trezirea"]) == 0, "test ceas: alarma");
    assert!(run(&["ceas", "alarma", "25:00", "x"]) == 1, "test ceas: ora 25 nu iese cu 1");
    assert!(run(&["ceas", "alarme"]) == 0 && run(&["ceas", "sterge", "1"]) == 0, "test ceas: alarme / sterge");
    assert!(run(&["ceas", "retea", "10.0.2.2", "18123"]) == 0, "test ceas: ora din retea");
    assert!(run(&["ceas", "acum"]) == 0, "test ceas: acum");
    // C-195 point 5: the board's clock on local time (as Windows leaves it): the zone +2 is no longer added.
    let settings = "/disk/config/settings.toml";
    let _ = fs::create("/disk/config", fs::Kind::Dir);
    let _ = fs::remove(settings);
    fs::create(settings, fs::Kind::File).expect("test: settings.toml");
    fs::write(settings, 0, b"fus_orar = \"+2\"\naltceva = \"pastrat\"\n").expect("test: settings.toml");
    assert!(ui::time_zone() == 2, "test ceas: fusul +2 pe ceasul UTC");
    assert!(run(&["ceas", "placa"]) == 0 && run(&["ceas", "placa", "local"]) == 0, "test ceas: placa local");
    let t = alloc::string::String::from_utf8(fs::read_all(settings).unwrap_or_default()).unwrap_or_default();
    assert!(t.contains("ceas_placa = \"local\"") && t.contains("fus_orar = \"+2\"") && t.contains("altceva = \"pastrat\""), "test ceas: setarile {:?}", t);
    assert!(ui::time_zone() == 0, "test ceas: ceasul local, fusul nu se adauga");
    assert!(run(&["ceas", "placa", "bla"]) == 1, "test ceas: placa bla");
    serial_println!("test: ceas: ceasul placii pe ora locala OK");
    serial_println!("test: ceas din terminal OK");
    // An alarm for this very minute (the test disk has no time zone: the local time is the clock's).
    let mut t = drivers::rtc::now().expect("test: ceasul calculatorului");
    if t.second >= 50 {
        sched::sleep_ms(12_000);
        t = drivers::rtc::now().expect("test: ceasul calculatorului");
    }
    let line = alloc::format!("{:02}:{:02} da proba de alarma\n", t.hour, t.minute);
    let _ = fs::create("/disk/config", fs::Kind::Dir);
    let _ = fs::remove("/disk/config/alarme.txt");
    fs::create("/disk/config/alarme.txt", fs::Kind::File).expect("test: alarme.txt");
    fs::write("/disk/config/alarme.txt", 0, line.as_bytes()).expect("test: alarme.txt");
    let win = proc::spawn_path("/bin/ceas", &["ceas"]).expect("test: /bin/ceas");
    let deadline = arch::x86_64::apic::ticks() + 10 * arch::x86_64::apic::HZ;
    while !ui::top_window().is_some_and(|(o, _)| o == win) {
        assert!(arch::x86_64::apic::ticks() < deadline, "test ceas: fereastra nu porneste");
        sched::sleep_ms(50);
    }
    sched::sleep_ms(1500);
    serial_println!("CEAS: captura");
    sched::sleep_ms(1500); // the harness saves the screen now
    push_key(Key::Escape);
    sched::sleep_ms(400);
    push_key(Key::Escape);
    assert!(proc::wait(win) == 0, "test ceas: fereastra nu iese cu 0");
    serial_println!("test: ceas OK");
}

/// P6-TUF-124 (laborator L2), scenario `pdf-adnotari`: the annotations and the form of K.G.B.'s test PDFs listed;
/// a form filled and a note added from the terminal (the original bytes stay the first part of the new file, also for a
/// PDF 1.5 cross-reference stream); a file with a broken cross-reference refused; then in the window: Tab to the name
/// field, a letter typed, Tab + Space unticks the box, c + a note, a = the list, Ctrl+S, and the saved file read back.
#[cfg(feature = "test-pdf-adnotari")]
fn test_pdf_annotations() {
    use alloc::string::String;
    use drivers::keyboard::{Key, push_key};
    let wait_for = |what: &str, ok: &dyn Fn() -> bool| {
        let deadline = arch::x86_64::apic::ticks() + 10 * arch::x86_64::apic::HZ;
        while !ok() {
            assert!(arch::x86_64::apic::ticks() < deadline, "test pdf-adnotari: {}", what);
            sched::sleep_ms(50);
        }
    };
    let top_named = |name: &str| -> Option<u64> {
        let (owner, _) = ui::top_window()?;
        proc::list().into_iter().find(|(id, n)| *id == owner && n == name).map(|(id, _)| id)
    };
    let run = |args: &[&str]| -> i64 {
        let app = proc::spawn_path("/bin/pdf", args).expect("test: /bin/pdf");
        proc::wait(app)
    };
    let dir = "/disk/pdf";
    let form = alloc::format!("{}/formular.pdf", dir);
    assert!(run(&["pdf", "adnotari", &form]) == 0, "test pdf-adnotari: formularul nu se citeste");
    assert!(run(&["pdf", "adnotari", "/disk/pdf/semne-de-carte-si-legaturi.pdf"]) == 0, "test pdf-adnotari: legaturile");
    let filled = "/disk/pdf/completat.pdf";
    assert!(run(&["pdf", "completeaza", &form, "Nume=Maria Ionescu", "Acord=nu", "--in", filled]) == 0, "test pdf-adnotari: completeaza");
    let original = fs::read_all(&form).expect("test: formular");
    let new = fs::read_all(filled).expect("test: completat");
    assert!(new.len() > original.len() && new[..original.len()] == original[..], "test pdf-adnotari: inceputul fisierului s-a schimbat");
    assert!(run(&["pdf", "adnotari", filled]) == 0, "test pdf-adnotari: completat nu se citeste");
    serial_println!("test: pdf-adnotari: formularul completat, originalul neatins la inceputul fisierului");
    let v15 = "/disk/pdf/xref-stream-pdf15.pdf";
    assert!(run(&["pdf", "nota", v15, "2", "Verificat in OS", "--in", "/disk/pdf/nota15.pdf"]) == 0, "test pdf-adnotari: nota pe PDF 1.5");
    assert!(run(&["pdf", "adnotari", "/disk/pdf/nota15.pdf"]) == 0, "test pdf-adnotari: nota15 nu se citeste");
    assert!(run(&["pdf", "text", "/disk/pdf/nota15.pdf", "2"]) == 0, "test pdf-adnotari: textul dupa nota");
    let broken = "/disk/pdf/stricat-xref-gresit.pdf";
    let before = fs::read_all(broken).unwrap_or_default();
    assert!(run(&["pdf", "nota", broken, "1", "nu"]) == 1, "test pdf-adnotari: fisierul stricat nu e refuzat");
    assert!(fs::read_all(broken).unwrap_or_default() == before, "test pdf-adnotari: fisierul stricat scris peste");
    serial_println!("test: pdf-adnotari: fisierul cu tabelul stricat refuzat, nescris");
    let work = "/disk/pdf/lucru.pdf";
    let _ = fs::remove(work);
    fs::create(work, fs::Kind::File).expect("test pdf-adnotari: lucru.pdf");
    fs::write(work, 0, &original).expect("test pdf-adnotari: scriere");
    let p = proc::spawn_path("/bin/pdf", &["pdf", work]).expect("test: /bin/pdf");
    wait_for("pdf nu porneste", &|| top_named("pdf").is_some());
    sched::sleep_ms(500);
    let keys = |ks: &[Key]| {
        for k in ks {
            push_key(*k);
            sched::sleep_ms(80);
        }
    };
    keys(&[Key::Tab, Key::Char('!'), Key::Tab, Key::Char(' '), Key::Enter, Key::Char('c')]);
    for ch in "Nota din OS".chars() {
        push_key(Key::Char(ch));
        sched::sleep_ms(50);
    }
    keys(&[Key::Enter, Key::Char('a')]);
    sched::sleep_ms(300);
    push_key(Key::Ctrl('s'));
    wait_for("Ctrl+S nu salveaza", &|| fs::read_all(work).is_ok_and(|d| d.len() > original.len()));
    sched::sleep_ms(500);
    serial_println!("PDF-ADNOTARI: captura");
    sched::sleep_ms(1500); // the harness saves the screen now
    push_key(Key::Escape);
    assert!(proc::wait(p) == 0, "test pdf-adnotari: Esc nu inchide un document salvat");
    let saved = fs::read_all(work).unwrap_or_default();
    assert!(saved[..original.len()] == original[..], "test pdf-adnotari: fereastra a schimbat inceputul fisierului");
    assert!(run(&["pdf", "adnotari", work]) == 0, "test pdf-adnotari: documentul salvat nu se citeste");
    let _ = String::new();
    serial_println!("test: pdf-adnotari OK");
}

#[cfg(feature = "test-pdf")]
fn test_pdf() {
    use drivers::keyboard::{Key, push_key};
    let run = |args: &[&str]| -> i64 {
        let id = proc::spawn_path("/bin/pdf", args).expect("test: /bin/pdf");
        proc::wait(id)
    };
    for f in ["simplu", "comprimat", "gs", "reparat"] {
        let pdf = alloc::format!("/disk/pdf/{}.pdf", f);
        let txt = alloc::format!("/disk/pdf/{}.txt", f);
        assert!(run(&["pdf", "info", &pdf]) == 0, "test pdf: info {}", f);
        assert!(run(&["pdf", "text", &pdf, "--in", &txt]) == 0, "test pdf: text {}", f);
    }
    assert!(run(&["pdf", "text", "/disk/pdf/simplu.pdf", "2"]) == 0, "test pdf: pagina 2");
    assert!(run(&["pdf", "text", "/disk/pdf/simplu.pdf", "3"]) == 1, "test pdf: pagina 3 nu iese cu 1");
    assert!(run(&["pdf", "info", "/disk/pdf/parola.pdf"]) == 1, "test pdf: parola.pdf nu iese cu 1");
    assert!(run(&["pdf", "info", "/disk/pdf/stricat.pdf"]) == 1, "test pdf: stricat.pdf nu iese cu 1");
    assert!(run(&["pdf", "info", "/disk/pdf/lipsa.pdf"]) == 1, "test pdf: lipsa.pdf nu iese cu 1");
    serial_println!("test: pdf din terminal OK");
    let win = proc::spawn_path("/bin/pdf", &["pdf", "/disk/pdf/simplu.pdf"]).expect("test: /bin/pdf");
    let deadline = arch::x86_64::apic::ticks() + 10 * arch::x86_64::apic::HZ;
    while !ui::top_window().is_some_and(|(o, _)| o == win) {
        assert!(arch::x86_64::apic::ticks() < deadline, "test pdf: fereastra nu porneste");
        sched::sleep_ms(50);
    }
    sched::sleep_ms(800);
    push_key(Key::Char('n'));
    sched::sleep_ms(500);
    push_key(Key::Char('p'));
    sched::sleep_ms(1000);
    serial_println!("PDF: captura");
    sched::sleep_ms(1500); // the harness saves the screen now
    push_key(Key::Escape);
    assert!(proc::wait(win) == 0, "test pdf: fereastra nu iese cu 0");
    serial_println!("test: pdf OK");
}

#[cfg(feature = "test-sunet")]
fn test_sound() {
    let run = |args: &[&str]| -> i64 {
        let id = proc::spawn_path("/bin/sunet", args).expect("test: /bin/sunet");
        proc::wait(id)
    };
    assert!(drivers::hda::HDA.lock().is_some(), "test sunet: placa de sunet nu a pornit in masina virtuala");
    assert!(run(&["sunet"]) == 0, "test sunet: info");
    assert!(run(&["sunet", "porneste"]) == 0, "test sunet: porneste (deja pornita)");
    assert!(run(&["sunet", "ton", "5", "100"]) == 1, "test sunet: 5 Hz nu iese cu 1");
    assert!(run(&["sunet", "volum", "101"]) == 1, "test sunet: volum 101 nu iese cu 1");
    assert!(run(&["sunet", "ton", "440", "1000", "50"]) == 0, "test sunet: tonul");
    let (played, underruns) = drivers::hda::HDA.lock().as_ref().map(|h| (h.played, h.underruns)).unwrap_or((0, 0));
    serial_println!("test: sunet: {} octeti cantati de placa, {} goluri", played, underruns);
    assert!(played >= 192_000, "test sunet: placa nu a cantat tot tonul");
    sched::sleep_ms(1500); // the follower stops the idle stream after a second
    assert!(drivers::hda::HDA.lock().as_ref().is_some_and(|h| !h.running), "test sunet: fluxul nu se opreste singur");
    assert!(run(&["sunet"]) == 0, "test sunet: info dupa");
    serial_println!("test: sunet OK");
}

#[cfg(feature = "test-player")]
fn test_player() {
    use drivers::keyboard::{Key, push_key};
    let run = |args: &[&str]| -> i64 {
        let id = proc::spawn_path("/bin/player", args).expect("test: /bin/player");
        proc::wait(id)
    };
    let m = |f: &str| alloc::format!("/disk/muzica/{}", f);
    for f in ["a-stereo-48k-16.wav", "b-mono-44k-8.wav", "c-mono-22k-24.wav"] {
        assert!(run(&["player", "info", &m(f)]) == 0, "test player: info {}", f);
    }
    assert!(run(&["player", "info", &m("z-stricat.wav")]) == 1, "test player: stricat.wav nu iese cu 1");
    assert!(run(&["player", "info", &m("z-adpcm.wav")]) == 1, "test player: adpcm.wav nu iese cu 1");
    assert!(run(&["player", "info", &m("lipsa.wav")]) == 1, "test player: lipsa.wav nu iese cu 1");
    // FLAC (step 3): every sample file decoded to raw samples on the disk (tools/after-player.sh compares with `flac -d`).
    for f in ["d-flac-16-stereo-44k", "e-flac-24-mono-96k", "f-flac-0-fix", "g-flac-pierduti-24", "h-flac-lpc32", "i-flac-8-biti"] {
        let src = m(&alloc::format!("{}.flac", f));
        assert!(run(&["player", "info", &src]) == 0, "test player: info {}", f);
        assert!(run(&["player", "pcm", &src, &m(&alloc::format!("{}.raw", f))]) == 0, "test player: pcm {}", f);
    }
    assert!(run(&["player", "info", &m("z-flac-stricat.flac")]) == 1, "test player: z-flac-stricat.flac nu iese cu 1");
    serial_println!("test: player FLAC OK");
    // Ogg Vorbis (step 3b): decoded to raw samples on the disk (tools/after-player.sh compares with `oggdec`, +-1).
    for f in ["j-vorbis-stereo-44k-q3", "k-vorbis-mono-22k-q0", "l-vorbis-48k-q8-tranz", "m-vorbis-8k-qm1"] {
        let src = m(&alloc::format!("{}.ogg", f));
        assert!(run(&["player", "info", &src]) == 0, "test player: info {}", f);
        assert!(run(&["player", "pcm", &src, &m(&alloc::format!("{}.raw", f))]) == 0, "test player: pcm {}", f);
    }
    assert!(run(&["player", "info", &m("z-vorbis-stricat.ogg")]) == 1, "test player: z-vorbis-stricat.ogg nu iese cu 1");
    serial_println!("test: player Vorbis OK");
    // The four tones, in order, with silence between them (the card keeps playing silence for a second when idle).
    for f in ["a-stereo-48k-16.wav", "b-mono-44k-8.wav", "c-mono-22k-24.wav", "g-flac-pierduti-24.flac"] {
        assert!(run(&["player", "canta", &m(f)]) == 0, "test player: canta {}", f);
        sched::sleep_ms(400);
    }
    serial_println!("test: player din terminal OK");
    sched::sleep_ms(1500); // the stream stops: what the window plays comes after a gap
    let win = proc::spawn_path("/bin/player", &["player", &m("a-stereo-48k-16.wav")]).expect("test: /bin/player");
    let deadline = arch::x86_64::apic::ticks() + 10 * arch::x86_64::apic::HZ;
    while !ui::top_window().is_some_and(|(o, _)| o == win) {
        assert!(arch::x86_64::apic::ticks() < deadline, "test player: fereastra nu porneste");
        sched::sleep_ms(50);
    }
    sched::sleep_ms(600);
    push_key(Key::Char(' ')); // pause
    sched::sleep_ms(300);
    push_key(Key::Char('-')); // volume 90%
    sched::sleep_ms(300);
    serial_println!("PLAYER: captura");
    sched::sleep_ms(1500); // the harness saves the screen now
    push_key(Key::Char('n')); // next file: plays b
    sched::sleep_ms(800);
    push_key(Key::Escape);
    assert!(proc::wait(win) == 0, "test player: fereastra nu iese cu 0");
    serial_println!("test: player OK");
}

#[cfg(feature = "test-video")]
fn test_video() {
    use drivers::keyboard::{Key, push_key};
    let run = |args: &[&str]| -> i64 {
        let id = proc::spawn_path("/bin/video", args).expect("test: /bin/video");
        proc::wait(id)
    };
    let v = |f: &str| alloc::format!("/disk/video/{}", f);
    assert!(run(&["video", "info", &v("a-film-320x240.avi")]) == 0, "test video: info a");
    assert!(run(&["video", "info", &v("b-film-fara-sunet.avi")]) == 0, "test video: info b");
    assert!(run(&["video", "info", &v("z-xvid.avi")]) == 1, "test video: XVID nu iese cu 1");
    assert!(run(&["video", "info", &v("z-stricat.avi")]) == 1, "test video: stricat nu iese cu 1");
    // Frames saved as PNG (tools/after-video.sh compares them with PIL): 1 and 23 have no Huffman tables of their own.
    for (f, n) in [("a-film-320x240.avi", "0"), ("a-film-320x240.avi", "1"), ("a-film-320x240.avi", "23"), ("b-film-fara-sunet.avi", "4")] {
        let out = v(&alloc::format!("{}-{}.png", &f[..1], n));
        assert!(run(&["video", "cadru", &v(f), n, &out]) == 0, "test video: cadrul {} din {}", n, f);
    }
    assert!(run(&["video", "cadru", &v("a-film-320x240.avi"), "24", &v("x.png")]) == 1, "test video: cadrul 24 nu iese cu 1");
    serial_println!("test: video din terminal OK");
    let win = proc::spawn_path("/bin/video", &["video", &v("a-film-320x240.avi")]).expect("test: /bin/video");
    let deadline = arch::x86_64::apic::ticks() + 10 * arch::x86_64::apic::HZ;
    while !ui::top_window().is_some_and(|(o, _)| o == win) {
        assert!(arch::x86_64::apic::ticks() < deadline, "test video: fereastra nu porneste");
        sched::sleep_ms(50);
    }
    sched::sleep_ms(1000);
    serial_println!("VIDEO: captura");
    sched::sleep_ms(2500); // the harness saves the screen; the film (2 s) plays to its end
    push_key(Key::Escape);
    assert!(proc::wait(win) == 0, "test video: fereastra nu iese cu 0");
    serial_println!("test: video OK");
}

/// P6-TUF-29, scenario `discuri`: the Disks app on an NVMe disk with three partitions (as in `disc-propriu`), the SATA
/// test disk and a stick. The list must hold all three with their partitions and mounts; the health of the NVMe disk
/// (health log) and of the SATA disk (SMART) is read and judged; the stick has none; a wrong disk number fails. Then the
/// window (screenshot). Nothing is written to any disk by the app: the sectors read back the same afterwards.
#[cfg(feature = "test-discuri")]
fn test_disks() {
    use drivers::keyboard::{Key, push_key};
    let run = |args: &[&str]| -> i64 {
        let id = proc::spawn_path("/bin/discuri", args).expect("test: /bin/discuri");
        proc::wait(id)
    };
    let list = block::list_text();
    for l in list.lines() {
        info!("test: discuri: {}", l);
    }
    let has = |a: &str| list.lines().any(|l| l.contains(a));
    assert!(has("disc\t0\tnvme\tQEMU NVMe Ctrl"), "test discuri: lipseste discul NVMe");
    assert!(has("parte\t0\t2\tGPT\tdate de baza (FAT sau NTFS)\t71680\t77824\tFAT\tda\t/disk"), "test discuri: partitia 2 NVMe");
    assert!(has("parte\t0\t3\tGPT\tLinux\t149504\t8192\tformat necunoscut\t-\t-"), "test discuri: partitia Linux");
    assert!(has("\tsata\t"), "test discuri: lipseste discul SATA");
    assert!(has("\tusb\t") && list.contains("\t/usb\n"), "test discuri: lipseste stickul montat la /usb");
    // A checksum of the first MiB of every disk before and after: the app only reads.
    let sums = || -> alloc::vec::Vec<u64> {
        (0..3).map(|i| block::checksum(i, 2048)).collect()
    };
    let before = sums();
    assert!(run(&["discuri", "lista"]) == 0, "test discuri: lista");
    assert!(run(&["discuri", "sanatate", "0"]) == 0, "test discuri: sanatatea NVMe");
    assert!(run(&["discuri", "sanatate", "1"]) == 0, "test discuri: sanatatea SATA");
    assert!(run(&["discuri", "sanatate", "2"]) == 0, "test discuri: sanatatea stickului");
    assert!(run(&["discuri", "sanatate", "9"]) == 1, "test discuri: discul 9 nu iese cu 1");
    serial_println!("test: discuri din terminal OK");
    let win = proc::spawn_path("/bin/discuri", &["discuri"]).expect("test: /bin/discuri");
    let deadline = arch::x86_64::apic::ticks() + 10 * arch::x86_64::apic::HZ;
    while !ui::top_window().is_some_and(|(o, _)| o == win) {
        assert!(arch::x86_64::apic::ticks() < deadline, "test discuri: fereastra nu porneste");
        sched::sleep_ms(50);
    }
    sched::sleep_ms(800);
    serial_println!("DISCURI: captura");
    sched::sleep_ms(1500);
    push_key(Key::Down);
    sched::sleep_ms(300);
    push_key(Key::Down);
    sched::sleep_ms(300);
    push_key(Key::Escape);
    assert!(proc::wait(win) == 0, "test discuri: fereastra nu iese cu 0");
    assert!(sums() == before, "test discuri: s-a schimbat ceva pe un disc");
    serial_println!("test: discuri: nimic scris pe discuri (sume la fel)");
    serial_println!("test: discuri OK");
}

/// P6-365 (C-184), scenario `pregateste-disc`: an NVMe disk like the workstation's SSD after Adrian shrinks C: (GPT: an
/// EFI FAT32 partition, an "NTFS" partition = Windows, an empty basic-data partition of "100 GB" = ~93 GiB, a small
/// empty one). The list must allow only the empty ~93 GiB one; the others are refused with their reason; a code is needed (none,
/// wrong, reused = refused, nothing written); with the right code that partition becomes FAT32 with `cyber.rw` (opened
/// by the OS's own FAT driver, writable); the EFI and "NTFS" partitions and the partition table read back the same; a
/// second preparation of the same partition is refused (it now has FAT).
#[cfg(feature = "test-pregatire")]
fn test_prepare_disk() {
    use alloc::string::String;
    use fs::pregatire;
    let run = |args: &[&str]| -> String {
        let rows = pregatire::command(args);
        for r in &rows {
            info!("test: pregatire: {}", r);
        }
        rows.join("\n")
    };
    assert!(pregatire::self_test(), "test pregatire: marimea FAT");
    let (nvme, dev) = block::devices().into_iter().find(|(_, n, _)| *n == "nvme").map(|(i, _, d)| (i, d)).expect("test: discul NVMe");
    // FNV-1a over a range of sectors.
    let sum = |start: u64, count: u64| -> u64 {
        let mut buf = alloc::vec![0u8; 64 * 512];
        let mut h = 0xcbf2_9ce4_8422_2325u64;
        let mut lba = start;
        while lba < start + count {
            let n = (start + count - lba).min(64);
            dev.read(lba, &mut buf[..n as usize * 512]).expect("test: citire");
            for &b in &buf[..n as usize * 512] {
                h = (h ^ b as u64).wrapping_mul(0x100_0000_01b3);
            }
            lba += n;
        }
        h
    };
    // The table (34 sectors), the EFI partition, the "NTFS" partition, the small one, the GPT backup at the end.
    let ranges = [(0u64, 34u64), (2048, 34 * 2048), (71680, 64 * 2048), (209_920_000, 50 * 2048), (dev.sectors() - 33, 33)];
    let before: alloc::vec::Vec<u64> = ranges.iter().map(|&(s, c)| sum(s, c)).collect();
    let list = run(&[]);
    let d = alloc::format!("disc {} (nvme)", nvme);
    let has = |t: &str, a: &str, b: &str| t.lines().any(|l| l.contains(a) && l.contains(b));
    assert!(has(&list, &alloc::format!("{} partitia 1", d), "nu: tipul e EFI"), "test pregatire: EFI");
    assert!(has(&list, &alloc::format!("{} partitia 2", d), "are deja NTFS"), "test pregatire: NTFS");
    assert!(has(&list, &alloc::format!("{} partitia 3", d), "SE POATE PREGATI"), "test pregatire: partitia goala");
    assert!(has(&list, &alloc::format!("{} partitia 4", d), "sub 90 GiB"), "test pregatire: partitia mica");
    let n = alloc::format!("{}", nvme);
    assert!(run(&[&n, "2"]).contains("refuzat"), "test pregatire: NTFS fara refuz");
    assert!(run(&[&n, "4"]).contains("refuzat"), "test pregatire: partitia mica fara refuz");
    assert!(run(&[&n, "3", "123456"]).contains("niciun cod cerut"), "test pregatire: fara cod cerut");
    let shown = run(&[&n, "3"]);
    let code = shown.split_whitespace().last().expect("test: codul").parse::<u32>().expect("test: codul e numar");
    let wrong = alloc::format!("{}", if code == 999_999 { 100_000 } else { code + 1 });
    assert!(run(&[&n, "3", &wrong]).contains("nu se potriveste"), "test pregatire: cod gresit");
    // The code is gone after one try (right or wrong).
    assert!(run(&[&n, "3", &alloc::format!("{}", code)]).contains("niciun cod cerut"), "test pregatire: codul refolosit");
    let p3 = 71680 + 64 * 2048;
    assert!(sum(p3, 64) == sum(p3 + 64, 64), "test pregatire: s-a scris ceva fara cod");
    serial_println!("test: pregatire: fara cod / cod gresit / cod refolosit: refuzat, nimic scris");
    let shown = run(&[&n, "3"]);
    let code = shown.split_whitespace().last().expect("test: codul").parse::<u32>().expect("test: codul e numar");
    let done = run(&[&n, "3", &alloc::format!("{}", code)]);
    assert!(done.contains("GATA") && done.contains("cu cyber.rw"), "test pregatire: formatarea");
    let after: alloc::vec::Vec<u64> = ranges.iter().map(|&(s, c)| sum(s, c)).collect();
    assert!(after == before, "test pregatire: s-a schimbat ceva in afara partitiei 3");
    serial_println!("test: pregatire: tabela, EFI, NTFS si partitia mica neatinse (sume la fel)");
    // The OS's own FAT driver opens it, writable, and a file can be written and read back.
    let fat = fs::fat32::Fat32::new(alloc::boxed::Box::new(block::Partition::new(
        alloc::boxed::Box::new(block::Shared(dev.clone())), p3, 100 * 1024 * 1024 * 2 + 2048,
    ))).expect("test: FAT32 nou");
    assert!(fat.writable(), "test pregatire: fara cyber.rw");
    serial_println!("test: pregatire: FAT32 deschis de OS, cu cyber.rw");
    assert!(run(&[]).lines().any(|l| l.contains(&alloc::format!("{} partitia 3", d)) && l.contains("are deja FAT")), "test pregatire: a doua oara");
    assert!(shell_refuses("pregateste-disc") && shell_refuses("pregateste-disc 0 3 123456"), "test pregatire: pe lista alba");
    serial_println!("test: pregatire: refuzat in lista automata / hub");
    serial_println!("test: pregatire OK");
}

/// P6-400 (C-188), scenario `pregateste-disc-semnat`: the Kingston SATA disk of P6-394 plus the NVMe disk of P6-365
/// (Windows' disk, with its own empty ~93 GiB partition that WOULD pass by hand). `agent-disc` must refuse, with nothing
/// written: no `permite-disc`, a wrong signature, a wrong size, the NVMe kind, the MSR; then the good line formats
/// partition 2 of the SATA disk only (table, MSR, GPT backup and the whole NVMe table area unchanged), and the same line
/// again is refused (number taken). The pure gate and the disk choice (two matches) are checked too.
#[cfg(feature = "test-pregatire-semnat")]
fn test_prepare_signed() {
    use alloc::format;
    use alloc::string::String;
    shell::agentplaca::disk_self_test();
    assert!(fs::pregatire::pick_self_test(), "test pregatire-semnat: alegerea discului");
    let (_, sata) = block::devices().into_iter().find(|(_, n, _)| *n == "sata").map(|(i, _, d)| (i, d)).expect("test: discul SATA");
    let (_, nvme) = block::devices().into_iter().find(|(_, n, _)| *n == "nvme").map(|(i, _, d)| (i, d)).expect("test: discul NVMe");
    let sum = |dev: &alloc::sync::Arc<dyn block::BlockDevice>, start: u64, count: u64| -> u64 {
        let mut buf = alloc::vec![0u8; 64 * 512];
        let mut h = 0xcbf2_9ce4_8422_2325u64;
        let mut lba = start;
        while lba < start + count {
            let n = (start + count - lba).min(64);
            dev.read(lba, &mut buf[..n as usize * 512]).expect("test: citire");
            for &b in &buf[..n as usize * 512] {
                h = (h ^ b as u64).wrapping_mul(0x100_0000_01b3);
            }
            lba += n;
        }
        h
    };
    let e2 = fs::part::list(sata.as_ref()).into_iter().find(|e| e.number == 2).expect("test: partitia 2");
    let snapshot = || -> alloc::vec::Vec<u64> {
        let mut v: alloc::vec::Vec<u64> = [(0u64, 34u64), (34, 32768), (sata.sectors() - 33, 33)].iter().map(|&(s, c)| sum(&sata, s, c)).collect();
        // The NVMe disk: its table and the first sectors of every partition.
        v.push(sum(&nvme, 0, 34));
        for e in fs::part::list(nvme.as_ref()) {
            v.push(sum(&nvme, e.start, 16));
        }
        v
    };
    let p2_head = || sum(&sata, e2.start, 16);
    let before = snapshot();
    let p2_before = p2_head();
    let _ = fs::create("/etc/hub", fs::Kind::Dir);
    let put = |p: &str, d: &[u8]| {
        let _ = fs::create(p, fs::Kind::File);
        fs::write(p, 0, d).expect("test: scriere");
    };
    let key = b"cheie-de-proba-pregateste-disc-semnat-P6-400";
    put("/etc/hub/live.cheie", key);
    let _ = fs::remove("/etc/hub/permite-disc");
    let kingston = format!("{}", sata.sectors());
    let line = |nr: u32, cmd: &str, sig: Option<&str>| -> String {
        let s = sig.map(String::from).unwrap_or_else(|| shell::agentplaca::sign(key, nr, cmd));
        let out = shell::live::run_captured_pub(&format!("agent-disc {} {} {}", nr, s, cmd));
        for r in out.lines() {
            info!("test: pregatire-semnat: [{}] {}", nr, r);
        }
        out
    };
    let good = format!("pregateste-disc-semnat {} sata 2", kingston);
    // 1. No permite-disc on the stick.
    assert!(line(1, &good, None).contains("REFUZAT: comanda scrie pe disc: fara fisierul hub/permite-disc"), "test pregatire-semnat: fara permite-disc");
    put("/etc/hub/permite-disc", b"da\n");
    // 2. Wrong signature.
    assert!(line(2, &good, Some(&"ab".repeat(32))).contains("REFUZAT: semnatura gresita"), "test pregatire-semnat: semnatura");
    // 3. Wrong size (one sector more).
    let wrong = format!("pregateste-disc-semnat {} sata 2", sata.sectors() + 1);
    assert!(line(3, &wrong, None).contains("niciun disc SATA cu"), "test pregatire-semnat: marimea");
    // 4. The NVMe disk, with its right size and its partition that passes by hand: refused anyway.
    let nv = format!("pregateste-disc-semnat {} nvme 3", nvme.sectors());
    assert!(line(4, &nv, None).contains("discul NVMe (cu Windows) nu se pregateste niciodata"), "test pregatire-semnat: NVMe");
    let nv2 = format!("pregateste-disc-semnat {} sata 3", nvme.sectors());
    assert!(line(5, &nv2, None).contains("niciun disc SATA cu"), "test pregatire-semnat: NVMe numit sata");
    // 5. The MSR of the SATA disk.
    let msr = format!("pregateste-disc-semnat {} sata 1", kingston);
    let r = line(6, &msr, None);
    assert!(r.contains("tabela INAINTE") && r.contains("rezervata Microsoft") && r.contains("REFUZAT"), "test pregatire-semnat: MSR");
    assert!(snapshot() == before && p2_head() == p2_before, "test pregatire-semnat: un refuz a scris ceva");
    serial_println!("test: pregatire-semnat: fara permite-disc / semnatura gresita / marime gresita / NVMe / MSR: refuzat, nimic scris");
    // 6. The good line.
    let done = line(7, &good, None);
    assert!(done.contains("tabela INAINTE") && done.contains("pregateste-disc: GATA: disc") && done.contains("tabela DUPA"), "test pregatire-semnat: formatarea");
    assert!(!done.contains("REFUZAT"), "test pregatire-semnat: refuz la linia buna");
    assert!(snapshot() == before, "test pregatire-semnat: s-a schimbat ceva in afara partitiei 2 a discului SATA");
    serial_println!("test: pregatire-semnat: tabela, MSR, copia GPT si discul NVMe neatinse (sume la fel)");
    let fat = fs::fat32::Fat32::new(alloc::boxed::Box::new(block::Partition::new(
        alloc::boxed::Box::new(block::Shared(sata.clone())), e2.start, e2.sectors,
    ))).expect("test: FAT32 nou");
    assert!(fat.writable(), "test pregatire-semnat: fara cyber.rw");
    serial_println!("test: pregatire-semnat: FAT32 deschis de OS, cu cyber.rw");
    // C-195 point 4: the key was used up: `permite-disc` is gone, `permite-disc-folosit-<data>` is there.
    assert!(done.contains("permite-disc folosit: redenumit /etc/hub/permite-disc-folosit-"), "test pregatire-semnat: cheia folosita");
    let names: alloc::vec::Vec<String> = fs::list("/etc/hub").unwrap_or_default().into_iter().map(|(n, _)| n).collect();
    assert!(!names.iter().any(|n| n == "permite-disc"), "test pregatire-semnat: permite-disc a ramas: {:?}", names);
    assert!(names.iter().filter(|n| n.starts_with("permite-disc-folosit-")).count() == 1, "test pregatire-semnat: {:?}", names);
    serial_println!("test: pregatire-semnat: permite-disc de unica folosinta (redenumit dupa GATA)");
    // 7. The same signed line again (number taken); a fresh number without a new key is refused; with a new key the
    // now formatted partition is refused (it has FAT already) and the key stays (nothing was formatted).
    assert!(line(7, &good, None).contains("comanda repetata"), "test pregatire-semnat: repetata");
    assert!(line(8, &good, None).contains("fara fisierul hub/permite-disc"), "test pregatire-semnat: fara cheie noua");
    put("/etc/hub/permite-disc", b"da\n");
    assert!(line(9, &good, None).contains("are deja FAT"), "test pregatire-semnat: a doua oara");
    assert!(fs::kind("/etc/hub/permite-disc").is_ok(), "test pregatire-semnat: cheia s-a consumat fara formatare");
    assert!(shell::agentplaca::use_up_disk_key("/etc/hub", "20261208-1800").contains("permite-disc-folosit-20261208-1800"), "test: a doua redenumire");
    put("/etc/hub/permite-disc", b"da\n");
    assert!(shell::agentplaca::use_up_disk_key("/etc/hub", "20261208-1800").contains("permite-disc-folosit-20261208-1800-2"), "test: nume ocupat");
    let journal = String::from_utf8(fs::read_all("/etc/hub/agent-placa.txt").unwrap_or_default()).unwrap_or_default();
    assert!(journal.contains("7 incepe") && journal.contains("7 gata"), "test pregatire-semnat: jurnalul numerelor");
    // 8. The list allows the line (its own gate decides); `pregateste-disc` itself stays off the list.
    assert!(shell::auto::allowed(&format!("agent-disc 10 {} {}", "0".repeat(64), good)).is_ok(), "test pregatire-semnat: lista");
    assert!(shell::auto::allowed("pregateste-disc 1 2 123456").is_err(), "test pregatire-semnat: pregateste-disc pe lista");
    serial_println!("test: pregatire-semnat OK");
}

/// P6-394 (C-184, 7 Dec 09:18), scenario `pregateste-disc-sata`: Adrian's SATA SSD as Windows left it — a Kingston
/// SV300S37A240G (468 862 128 sectors) on the AHCI controller, cleaned with diskpart (`clean`, `convert gpt`): a
/// Microsoft-reserved partition, then ONE basic-data partition to the end of the disk, RAW, with old data of the Acer's
/// Windows still inside (and an old NTFS boot sector in the reserved partition). The reserved one must be refused, the big
/// one (~223.5 GiB) accepted and formatted; the table, the reserved partition and the GPT backup must stay the same.
#[cfg(feature = "test-pregatire-sata")]
fn test_prepare_sata() {
    use alloc::string::String;
    use fs::pregatire;
    let run = |args: &[&str]| -> String {
        let rows = pregatire::command(args);
        for r in &rows {
            info!("test: pregatire-sata: {}", r);
        }
        rows.join("\n")
    };
    let (sata, dev) = block::devices().into_iter().find(|(_, n, _)| *n == "sata").map(|(i, _, d)| (i, d)).expect("test: discul SATA");
    serial_println!("test: pregatire-sata: discul SATA are {} sectoare", dev.sectors());
    let sum = |start: u64, count: u64| -> u64 {
        let mut buf = alloc::vec![0u8; 64 * 512];
        let mut h = 0xcbf2_9ce4_8422_2325u64;
        let mut lba = start;
        while lba < start + count {
            let n = (start + count - lba).min(64);
            dev.read(lba, &mut buf[..n as usize * 512]).expect("test: citire");
            for &b in &buf[..n as usize * 512] {
                h = (h ^ b as u64).wrapping_mul(0x100_0000_01b3);
            }
            lba += n;
        }
        h
    };
    // The table, the reserved partition (with the old NTFS boot sector at 2048), the GPT backup at the end.
    let ranges = [(0u64, 34u64), (34, 32768), (dev.sectors() - 33, 33)];
    let before: alloc::vec::Vec<u64> = ranges.iter().map(|&(s, c)| sum(s, c)).collect();
    let list = run(&[]);
    let d = alloc::format!("disc {} (sata)", sata);
    let has = |t: &str, a: &str, b: &str| t.lines().any(|l| l.contains(a) && l.contains(b));
    assert!(has(&list, &alloc::format!("{} partitia 1", d), "nu: tipul e rezervata Microsoft"), "test pregatire-sata: MSR");
    assert!(has(&list, &alloc::format!("{} partitia 2", d), "223.5 GiB"), "test pregatire-sata: marimea");
    assert!(has(&list, &alloc::format!("{} partitia 2", d), "SE POATE PREGATI"), "test pregatire-sata: partitia mare");
    let n = alloc::format!("{}", sata);
    assert!(run(&[&n, "1"]).contains("refuzat"), "test pregatire-sata: MSR fara refuz");
    let shown = run(&[&n, "2"]);
    let code = shown.split_whitespace().last().expect("test: codul").parse::<u32>().expect("test: codul e numar");
    let e2 = fs::part::list(dev.as_ref()).into_iter().find(|e| e.number == 2).expect("test: partitia 2");
    let (p2, len) = (e2.start, e2.sectors);
    let done = run(&[&n, "2", &alloc::format!("{}", code)]);
    assert!(done.contains("GATA") && done.contains("cu cyber.rw"), "test pregatire-sata: formatarea");
    let after: alloc::vec::Vec<u64> = ranges.iter().map(|&(s, c)| sum(s, c)).collect();
    assert!(after == before, "test pregatire-sata: s-a schimbat ceva in afara partitiei 2");
    serial_println!("test: pregatire-sata: tabela, MSR si copia GPT neatinse (sume la fel)");
    let fat = fs::fat32::Fat32::new(alloc::boxed::Box::new(block::Partition::new(
        alloc::boxed::Box::new(block::Shared(dev.clone())), p2, len,
    ))).expect("test: FAT32 nou");
    assert!(fat.writable(), "test pregatire-sata: fara cyber.rw");
    serial_println!("test: pregatire-sata: FAT32 de 223 GiB deschis de OS, cu cyber.rw");
    assert!(has(&run(&[]), &alloc::format!("{} partitia 2", d), "are deja FAT"), "test pregatire-sata: a doua oara");
    serial_println!("test: pregatire-sata OK");
}

#[cfg(feature = "test-pregatire")]
fn shell_refuses(line: &str) -> bool {
    shell::auto::allowed(line).is_err() && shell::hubcmd::allowed(line).is_err()
}

/// P6-TUF-30, scenario `confidentialitate`: the Privacy page (display only). A program with limits runs (`hello limitat`:
/// one secret, one visible folder, only the "files" promise, then a refused spawn); a secret file, the bin, a web page
/// and the terminal history exist. `confidentialitate text` must show all of it; then the window (screenshot of the
/// Programe page, then every page). Nothing may change: the files are the same afterwards.
#[cfg(feature = "test-confidentialitate")]
fn test_privacy() {
    use drivers::keyboard::{Key, push_key};
    let put = |p: &str, data: &[u8]| {
        let _ = fs::remove(p);
        fs::create(p, fs::Kind::File).expect("test: fisier nou");
        fs::write(p, 0, data).expect("test: scriere");
    };
    for d in ["/disk/.cos", "/disk/documente", "/disk/config", "/tmp", "/tmp/web"] {
        let _ = fs::create(d, fs::Kind::Dir);
    }
    put("/disk/github.token", b"valoare de proba, nu e un token");
    put("/disk/.cos/vechi.txt", b"un fisier sters");
    put("/disk/documente/scrisoare.txt", b"Draga ...");
    put("/disk/config/istoric-terminal.txt", b"ls\nharta\n");
    put("/tmp/web/pagina.txt", b"o pagina citita");
    let snapshot = || -> alloc::vec::Vec<alloc::vec::Vec<u8>> {
        ["/disk/github.token", "/disk/.cos/vechi.txt", "/disk/config/istoric-terminal.txt", "/tmp/web/pagina.txt"]
            .iter()
            .map(|p| fs::read_all(p).unwrap_or_default())
            .collect()
    };
    let before = snapshot();
    let limited = proc::spawn_path("/bin/hello", &["hello", "limitat", "8000"]).expect("test: /bin/hello");
    sched::sleep_ms(500);
    let rows = proc::rights_list();
    for (id, name, r) in &rows {
        info!("test: confidentialitate: {} {} {}", id, name, r);
    }
    assert!(
        rows.iter().any(|(id, _, r)| *id == limited && r == "3\t/disk/documente:r--!\t/disk/github.token"),
        "test confidentialitate: drepturile lui hello limitat"
    );
    let run = proc::spawn_path("/bin/confidentialitate", &["confidentialitate", "text"]).expect("test: /bin/confidentialitate");
    assert!(proc::wait(run) == 0, "test confidentialitate: text");
    serial_println!("test: confidentialitate din terminal OK");
    let win = proc::spawn_path("/bin/confidentialitate", &["confidentialitate"]).expect("test: /bin/confidentialitate");
    let deadline = arch::x86_64::apic::ticks() + 10 * arch::x86_64::apic::HZ;
    while !ui::top_window().is_some_and(|(o, _)| o == win) {
        assert!(arch::x86_64::apic::ticks() < deadline, "test confidentialitate: fereastra nu porneste");
        sched::sleep_ms(50);
    }
    sched::sleep_ms(800);
    serial_println!("CONFIDENTIALITATE: captura");
    sched::sleep_ms(1500);
    for k in ['2', '3', '4', '5'] {
        push_key(Key::Char(k));
        sched::sleep_ms(300);
    }
    push_key(Key::Escape);
    assert!(proc::wait(win) == 0, "test confidentialitate: fereastra nu iese cu 0");
    assert!(proc::wait(limited) == 0, "test confidentialitate: hello limitat nu iese cu 0");
    assert!(snapshot() == before, "test confidentialitate: s-a schimbat un fisier");
    serial_println!("test: confidentialitate: nimic schimbat");
    serial_println!("test: confidentialitate OK");
}

/// P6-TUF-31, scenario `putere`: the power profile switch (only the choice). `putere info` / `putere performanta` from the
/// terminal keep the other settings; Settings finds the row by searching "putere", changes it and saves it without
/// losing the other lines; the `putere` window (screenshot) changes it with a key. Nothing else changes.
#[cfg(feature = "test-putere")]
fn test_power() {
    use drivers::keyboard::{Key, push_key};
    use input::{MouseEvent, push_mouse};
    let path = "/disk/config/settings.toml";
    let read = || alloc::string::String::from_utf8_lossy(&fs::read_all(path).unwrap_or_default()).into_owned();
    let wait_for = |what: &str, ok: &dyn Fn() -> bool| {
        let deadline = arch::x86_64::apic::ticks() + 10 * arch::x86_64::apic::HZ;
        while !ok() {
            assert!(arch::x86_64::apic::ticks() < deadline, "test putere: {}", what);
            sched::sleep_ms(20);
        }
    };
    let click = |x: usize, y: usize| {
        let (cx, cy) = ui::cursor().expect("test: serverul grafic nu merge");
        push_mouse(MouseEvent { dx: (x as isize - cx as isize) as i16, dy: (y as isize - cy as isize) as i16, buttons: 0 });
        push_mouse(MouseEvent { dx: 0, dy: 0, buttons: 1 });
        push_mouse(MouseEvent { dx: 0, dy: 0, buttons: 0 });
        sched::sleep_ms(250);
    };
    let run = |args: &[&str]| -> i64 {
        let id = proc::spawn_path("/bin/putere", args).expect("test: /bin/putere");
        proc::wait(id)
    };
    let _ = fs::create("/disk/config", fs::Kind::Dir);
    let _ = fs::remove(path);
    fs::create(path, fs::Kind::File).expect("test: setari");
    fs::write(path, 0, b"# setari de proba\nfus_orar = \"+2\"\ntastatura = \"ro\"\naltceva = \"pastrat\"\n").expect("test: setari");
    assert!(run(&["putere", "info"]) == 0, "test putere: info");
    assert!(run(&["putere", "performanta"]) == 0, "test putere: performanta");
    let t = read();
    assert!(
        t == "# setari de proba\nfus_orar = \"+2\"\ntastatura = \"ro\"\naltceva = \"pastrat\"\nputere = \"performanta\"\n",
        "test putere: setarile dupa `putere performanta`: {:?}",
        t
    );
    assert!(run(&["putere", "info"]) == 0, "test putere: info 2");
    assert!(run(&["putere", "turbo"]) == 2, "test putere: turbo nu iese cu 2");
    serial_println!("test: putere din terminal OK");

    // Settings: the search "putere" shows the row first; "schimba" moves performanta -> economic; Salveaza keeps the rest.
    let settings = proc::spawn_path("/bin/settings", &["settings", "putere"]).expect("test: settings");
    wait_for("setarile nu pornesc", &|| ui::top_window().is_some_and(|(o, _)| o == settings));
    sched::sleep_ms(300);
    let (_, (sx, sy)) = ui::top_window().unwrap();
    click(sx + 650, sy + 99); // schimba
    click(sx + 637, sy + 409); // Salveaza
    wait_for("setarile nu s-au salvat", &|| read().contains("putere = \"economic\""));
    let t = read();
    assert!(
        t.contains("fus_orar = \"+2\"") && t.contains("tastatura = \"ro\"") && t.contains("altceva = \"pastrat\"") && t.contains("# setari de proba"),
        "test putere: Setari a pierdut alte randuri: {:?}",
        t
    );
    push_key(Key::Escape);
    sched::sleep_ms(200);
    push_key(Key::Escape);
    assert!(proc::wait(settings) == 0, "test putere: setarile nu ies cu 0");
    serial_println!("test: putere in Setari OK");

    // P6-TUF-25 step 3: the panel "Actualizari": the two choices saved (the other lines kept), "Sari" on the release
    // the daily check announced; then the desktop's notice opens Setari at it.
    let announce = || {
        let a = "/disk/actualizare-disponibila.txt";
        let _ = fs::remove(a);
        fs::create(a, fs::Kind::File).expect("test: anunt");
        fs::write(a, 0, b"os-44\nmare\nproba de anunt\n").expect("test: anunt");
    };
    announce();
    let settings = proc::spawn_path("/bin/settings", &["settings"]).expect("test: settings");
    wait_for("setarile nu pornesc (2)", &|| ui::top_window().is_some_and(|(o, _)| o == settings));
    sched::sleep_ms(300);
    let (_, (sx, sy)) = ui::top_window().unwrap();
    click(sx + 60, sy + 271); // the panel "Actualizari"
    click(sx + 650, sy + 149); // Reparatii de securitate: schimba
    click(sx + 650, sy + 199); // Versiuni mari si mici: schimba
    click(sx + 637, sy + 409); // Salveaza
    wait_for("politica de actualizare nu s-a salvat", &|| {
        let t = read();
        t.contains("actualizari_securitate = \"intreaba\"") && t.contains("actualizari_mari = \"oprit\"")
    });
    assert!(read().contains("altceva = \"pastrat\"") && read().contains("putere = \"economic\""), "test putere: actualizarile au pierdut randuri");
    click(sx + 650, sy + 99); // Versiune noua: Sari
    wait_for("Sari nu a sarit os-44", &|| {
        fs::read_all("/disk/actualizare-sarita.txt").is_ok_and(|s| s == b"os-44\n") && fs::kind("/disk/actualizare-disponibila.txt").is_err()
    });
    push_key(Key::Escape);
    assert!(proc::wait(settings) == 0, "test putere: setarile (2) nu ies cu 0");
    announce();
    let desktop = proc::spawn_path("/bin/desktop", &["desktop"]).expect("test: desktop");
    let (_, h) = ui::screen_size().expect("test: fara ecran");
    sched::sleep_ms(2000);
    click(230, h - 16); // the notice on the bar
    let top_name = || ui::top_window().and_then(|(o, _)| proc::list().into_iter().find(|(id, _)| *id == o).map(|(_, n)| n));
    wait_for("anuntul nu deschide Setari", &|| top_name().as_deref() == Some("settings"));
    let opened = ui::top_window().map(|(o, _)| o).unwrap_or(0);
    proc::kill(opened);
    proc::wait(opened);
    proc::kill(desktop);
    proc::wait(desktop);
    let _ = fs::remove("/disk/actualizare-disponibila.txt");
    serial_println!("test: actualizari in Setari si pe desktop OK");

    let win = proc::spawn_path("/bin/putere", &["putere"]).expect("test: /bin/putere");
    wait_for("fereastra nu porneste", &|| ui::top_window().is_some_and(|(o, _)| o == win));
    sched::sleep_ms(600);
    serial_println!("PUTERE: captura");
    sched::sleep_ms(1500);
    push_key(Key::Char('2'));
    wait_for("tasta 2 nu a salvat echilibrat", &|| read().contains("putere = \"echilibrat\""));
    push_key(Key::Escape);
    assert!(proc::wait(win) == 0, "test putere: fereastra nu iese cu 0");
    assert!(read().contains("altceva = \"pastrat\""), "test putere: fereastra a pierdut alte randuri");
    serial_println!("test: putere OK");
}

/// P6-TUF-77, scenarios `joc-2048`, `mine`, `sah`: each game checks its rules (`--verifica`: the sliding of 2048, the
/// counting and uncovering of Mine, perft and a mate in one for chess), then is played in its window with the
/// keyboard and the mouse, with a fixed seed (`--samanta`), and photographed.
#[cfg(any(feature = "test-joc-2048", feature = "test-mine", feature = "test-sah"))]
fn test_games() {
    use drivers::keyboard::{Key, push_key};
    use input::{MouseEvent, push_mouse};
    let wait_for = |what: &str, ok: &dyn Fn() -> bool| {
        let deadline = arch::x86_64::apic::ticks() + 20 * arch::x86_64::apic::HZ;
        while !ok() {
            assert!(arch::x86_64::apic::ticks() < deadline, "test jocuri: {}", what);
            sched::sleep_ms(50);
        }
    };
    let check = |name: &str| {
        let id = proc::spawn_path(&alloc::format!("/bin/{}", name), &[name, "--verifica"]).expect("test: joc");
        assert!(proc::wait(id) == 0, "test jocuri: {} --verifica", name);
    };
    let open = |name: &str| -> u64 {
        let id = proc::spawn_path(&alloc::format!("/bin/{}", name), &[name, "--samanta", "5"]).expect("test: joc");
        wait_for("fereastra nu apare", &|| ui::top_window().is_some_and(|(o, _)| o == id));
        sched::sleep_ms(500);
        id
    };
    let key = |k: Key| {
        push_key(k);
        sched::sleep_ms(150);
    };
    let typed = |s: &str| {
        for c in s.chars() {
            push_key(if c == '\n' { Key::Enter } else { Key::Char(c) });
            sched::sleep_ms(80);
        }
        sched::sleep_ms(300);
    };
    // A click at (x, y) of the window's contents.
    let click = |x: usize, y: usize| {
        let (_, (sx, sy)) = ui::top_window().expect("test: fara fereastra");
        let (cx, cy) = ui::cursor().expect("test: serverul grafic nu merge");
        let (x, y) = (sx + x, sy + y);
        push_mouse(MouseEvent { dx: (x as isize - cx as isize) as i16, dy: (y as isize - cy as isize) as i16, buttons: 0 });
        push_mouse(MouseEvent { dx: 0, dy: 0, buttons: 1 });
        push_mouse(MouseEvent { dx: 0, dy: 0, buttons: 0 });
        sched::sleep_ms(400);
    };
    let close = |id: u64| {
        push_key(Key::Escape);
        assert!(proc::wait(id) == 0, "test jocuri: Esc nu inchide jocul");
    };
    #[cfg(feature = "test-joc-2048")]
    {
        check("joc-2048");
        let id = open("joc-2048");
        for k in [Key::Left, Key::Up, Key::Right, Key::Down, Key::Left, Key::Up] {
            key(k);
        }
        // The buttons under the board: "<" then "^" (y = 76 + 424 + 14 + 20).
        click(16 + 35, 534);
        click(16 + 78 + 35, 534);
        serial_println!("JOC2048: captura");
        sched::sleep_ms(1500);
        close(id);
        serial_println!("test: joc 2048 OK");
    }
    #[cfg(feature = "test-mine")]
    {
        check("mine");
        let id = open("mine");
        // The middle square by keyboard, a flag by keyboard, a click on a corner square, a flag by the button.
        key(Key::Char(' '));
        key(Key::Right);
        key(Key::Right);
        key(Key::Right);
        key(Key::Char('f'));
        // Squares of 480 / 9 = 53 pixels from (16, 56).
        click(16 + 26, 56 + 26);
        click(16 * 30 + 32 - 16 - 48, 27);
        click(16 + 8 * 53 + 26, 56 + 26);
        serial_println!("MINE: captura");
        sched::sleep_ms(1500);
        close(id);
        serial_println!("test: mine OK");
    }
    #[cfg(feature = "test-sah")]
    {
        check("sah");
        let id = open("sah");
        typed("e2e4\n");
        typed("e2e5\n");
        // g1 -> f3 with the mouse (squares of 56 from (28, 16), rank 1 at the bottom).
        click(28 + 6 * 56 + 28, 16 + 7 * 56 + 28);
        click(28 + 5 * 56 + 28, 16 + 5 * 56 + 28);
        typed("d2d4\n");
        serial_println!("SAH: captura");
        sched::sleep_ms(1500);
        key(Key::Char('u'));
        close(id);
        serial_println!("test: sah OK");
    }
}

/// P6-TUF-76, scenario `setari-mutare`: the settings go to one checked file and come back. From the terminal: export
/// (the secret key left out, the profile picture in), verifica (changes nothing), import (merged; the old file kept;
/// the picture back), a file changed by hand and a foreign file refused. Then the window's buttons in "Fisiere":
/// Exporta, Importa (first press checks, "Sigur?" takes it).
/// P6-TUF-85: the download accelerator against tools/descarca-test-server.py (10.0.2.2:18471): pieces in parallel with
/// the checksum, a server that cuts connections and asks for pauses, a cut on purpose and the resume, a server without
/// Range, a wrong checksum. tools/after-descarca.sh checks the files on the disk and what the server counted.
#[cfg(feature = "test-descarca")]
fn test_download() {
    assert!(net::wait_ready(5000), "test: DHCP nu a dat nicio adresa");
    let run = |args: &[&str]| -> i64 {
        let mut all = alloc::vec!["descarca"];
        all.extend_from_slice(args);
        let id = proc::spawn_path("/bin/descarca", &all).expect("test: /bin/descarca");
        proc::wait(id)
    };
    let s = "http://10.0.2.2:18471";
    let _ = fs::create("/disk/d", fs::Kind::Dir);
    let size = |p: &str| fs::read_all(p).map(|d| d.len()).unwrap_or(0);
    assert!(run(&[&alloc::format!("{}/muta", s), "/disk/d/unu.bin", "--sha256", &alloc::format!("{}/fisier.bin.sha256", s)]) == 0, "test descarca: bucati + suma");
    assert!(size("/disk/d/unu.bin") == 3 << 20 && fs::kind("/disk/d/unu.bin.descarc").is_err(), "test descarca: unu.bin");
    serial_println!("test: descarca: 4 bucati in paralel, suma verificata");
    assert!(run(&[&alloc::format!("{}/taie.bin", s), "/disk/d/taie.bin", "--bucati", "8"]) == 0, "test descarca: conexiuni taiate");
    assert!(size("/disk/d/taie.bin") == 3 << 20, "test descarca: taie.bin");
    serial_println!("test: descarca: 8 bucati, conexiuni taiate si pauze 503 trecute");
    assert!(run(&[&alloc::format!("{}/relua.bin", s), "/disk/d/relua.bin", "--test-oprire-dupa", "1200000"]) == 2, "test descarca: oprirea");
    assert!(fs::kind("/disk/d/relua.bin").is_err() && fs::kind("/disk/d/relua.bin.descarc/stare.txt").is_ok(), "test descarca: dupa oprire");
    assert!(run(&[&alloc::format!("{}/relua.bin", s), "/disk/d/relua.bin"]) == 0, "test descarca: reluarea");
    assert!(size("/disk/d/relua.bin") == 3 << 20, "test descarca: relua.bin");
    serial_println!("test: descarca: oprita la jumatate si reluata");
    assert!(run(&[&alloc::format!("{}/fara-range.bin", s), "/disk/d/fara.bin"]) == 0, "test descarca: fara Range");
    assert!(size("/disk/d/fara.bin") == 1 << 20, "test descarca: fara.bin");
    let bad = "0000000000000000000000000000000000000000000000000000000000000000";
    assert!(run(&[&alloc::format!("{}/fisier.bin", s), "/disk/d/rau.bin", "--sha256", bad]) == 1, "test descarca: suma gresita");
    assert!(fs::kind("/disk/d/rau.bin").is_err(), "test descarca: fisierul cu suma gresita a ramas");
    assert!(run(&[&alloc::format!("{}/muta", s), "/disk/d/unu.bin"]) == 1, "test descarca: destinatia exista");
    serial_println!("{}", fs::flush_all());
    serial_println!("test: descarca OK");
}

/// P6-TUF-86: SYS_SEEK + SYS_TRUNCATE from a program (`proba-seek`, on the FAT32 test disk), then truncation straight
/// through `fs` on FAT32 and in memory. tools/after-fs-seek.sh then runs fsck.fat (freed clusters, the free count) and
/// reads the files from Linux.
#[cfg(feature = "test-fs-seek")]
fn test_fs_seek() {
    let id = proc::spawn_path("/bin/proba-seek", &["proba-seek", "/disk/seek"]).expect("test: /bin/proba-seek");
    assert!(proc::wait(id) == 0, "test fs-seek: proba-seek a gasit greseli");
    assert!(fs::read_all("/disk/seek/jurnal.bin").as_deref() == Ok(b"din nou\n".as_slice()), "test fs-seek: jurnal.bin");
    assert!(fs::size("/disk/seek/scurtat.bin") == Ok(1000), "test fs-seek: scurtat.bin");
    serial_println!("test: fs-seek: pozitie, scriere la capat, scurtare si marire dintr-un program");

    // Straight through fs: shrinking a file of many clusters to inside its first cluster, twice the same length, growing.
    let p = "/disk/seek/mare.bin";
    fs::create(p, fs::Kind::File).unwrap();
    let data: alloc::vec::Vec<u8> = (0..20_000u32).map(|i| (i % 251) as u8).collect();
    fs::write(p, 0, &data).unwrap();
    let free_before = fs::space("/disk").ok().flatten().map(|s| s.1).unwrap_or(0);
    fs::truncate(p, 300).unwrap();
    fs::truncate(p, 300).unwrap();
    let free_after = fs::space("/disk").ok().flatten().map(|s| s.1).unwrap_or(0);
    assert!(fs::read_all(p).unwrap() == data[..300], "test fs-seek: mare.bin dupa scurtare");
    assert!(free_after > free_before, "test fs-seek: clusterele nu s-au eliberat ({} -> {})", free_before, free_after);
    serial_println!("test: fs-seek: FAT32 a eliberat {} octeti la scurtare", free_after - free_before);
    // In memory (ramfs) the same calls work.
    let _ = fs::create("/acasa", fs::Kind::Dir);
    let m = "/acasa/seek.txt";
    fs::create(m, fs::Kind::File).unwrap();
    fs::write(m, 0, b"0123456789").unwrap();
    fs::truncate(m, 4).unwrap();
    fs::truncate(m, 6).unwrap();
    assert!(fs::read_all(m).unwrap() == b"0123\0\0", "test fs-seek: in memorie");
    serial_println!("test: fs-seek: si in memorie");
    serial_println!("{}", fs::flush_all());
    serial_println!("test: fs-seek OK");
}

/// P6-TUF-89 step 1 (D-018): a program built with Rust's real `std` (std-cyber/hello-std): `println!`, the arguments,
/// `Vec` / `HashMap` (the heap is dlmalloc over SYS_MEM_MAP, the map's keys from SYS_RANDOM), 8 MiB at once, and the
/// exit code through `std::process::exit` (0 only with exactly two arguments after its name).
#[cfg(feature = "test-std")]
fn test_std() {
    let id = proc::spawn_path("/bin/hello-std", &["hello-std", "unu", "doi"]).expect("test: /bin/hello-std");
    let code = proc::wait(id);
    assert!(code == 0, "test std: hello-std a iesit cu {}", code);
    serial_println!("test: std: hello-std a mers si a iesit cu 0");
    // Step 2: the clocks, sleep and a line typed on the keyboard (queued before the program starts reading).
    use crate::drivers::keyboard::{Key, push_key};
    for c in "salut std".chars() {
        push_key(Key::Char(c));
    }
    push_key(Key::Enter);
    let id = proc::spawn_path("/bin/hello-std", &["hello-std", "ceas"]).expect("test: /bin/hello-std ceas");
    let code = proc::wait(id);
    assert!(code == 0, "test std: hello-std ceas a iesit cu {}", code);
    serial_println!("test: std: ceasul, somnul si tastatura merg");
    // Step 3: std::fs and std::path in a folder in memory (ramfs), made and removed by the program.
    let _ = crate::fs::create("/acasa", crate::fs::Kind::Dir);
    let id = proc::spawn_path("/bin/hello-std", &["hello-std", "fisiere", "/acasa/std"])
        .expect("test: /bin/hello-std fisiere");
    let code = proc::wait(id);
    assert!(code == 0, "test std: hello-std fisiere a iesit cu {}", code);
    assert!(crate::fs::size("/acasa/std").is_err(), "test std: /acasa/std a ramas");
    serial_println!("test: std: fisierele si caile merg (std::fs, std::path)");
    // A stack overflow lands in the unmapped gap under the 2 MiB stack: a page fault ends the program (-1).
    let id = proc::spawn_path("/bin/hello-std", &["hello-std", "stiva"]).expect("test: /bin/hello-std stiva");
    let code = proc::wait(id);
    assert!(code == -1, "test std: hello-std stiva a iesit cu {}", code);
    serial_println!("test: std: stiva depasita = page fault, programul oprit, nucleul merge");
    serial_println!("test: std OK");
}

/// P6-TUF-89 step 4: threads of a `std` program (spawn / join, Mutex, Condvar, RwLock, OnceLock, channels,
/// thread_local! with destructors, scope, park), all waiting through SYS_FUTEX; 420 threads in a row reuse their stacks.
#[cfg(feature = "test-std-fire")]
fn test_std_fire() {
    let id = proc::spawn_path("/bin/hello-std", &["hello-std", "fire"]).expect("test: /bin/hello-std fire");
    let code = proc::wait(id);
    assert!(code == 0, "test std-fire: hello-std fire a iesit cu {}", code);
    serial_println!("test: std-fire: firele, incuietorile si thread_local! din std merg");
    serial_println!("test: std-fire OK");
}

/// P6-TUF-86: K.G.B.'s store and core (office/kgb/kgb-store, kgb-core) in the OS: their own test files run by /bin/kgb-proba on the FAT32
/// disk, then a store written by one program and read again by another (from the disk, nothing kept in memory).
/// tools/after-kgb.sh then runs fsck.fat and reads the store's files from Linux.
#[cfg(feature = "test-kgb")]
fn test_kgb() {
    let run = |args: &[&str]| -> i64 {
        let mut all = alloc::vec!["kgb-proba"];
        all.extend_from_slice(args);
        let id = proc::spawn_path("/bin/kgb-proba", &all).expect("test: /bin/kgb-proba");
        proc::wait(id)
    };
    assert!(run(&[]) == 0, "test kgb: testele K.G.B.");
    serial_println!("test: kgb: testele K.G.B. trec in OS");
    assert!(run(&["pastreaza", "/disk/kgb"]) == 0, "test kgb: depozitul pastrat");
    assert!(run(&["verifica", "/disk/kgb"]) == 0, "test kgb: depozitul recitit");
    serial_println!("test: kgb: depozit scris de un program, recitit de altul");
    serial_println!("{}", fs::flush_all());
    serial_println!("test: kgb OK");
}

/// P6-TUF-89 step 5: the K.G.B. tests of `kgb` again, from `/bin/kgb-std`, built with the real std (no cyber_std,
/// zip / flate2 unchanged from crates.io); then the kept store and .docx, read again by another program.
#[cfg(feature = "test-kgb-std")]
fn test_kgb_std() {
    let run = |args: &[&str]| -> i64 {
        let mut all = alloc::vec!["kgb-std"];
        all.extend_from_slice(args);
        let id = proc::spawn_path("/bin/kgb-std", &all).expect("test: /bin/kgb-std");
        proc::wait(id)
    };
    assert!(run(&[]) == 0, "test kgb-std: testele K.G.B. cu std");
    serial_println!("test: kgb-std: testele K.G.B. trec in OS, construite cu std");
    assert!(run(&["pastreaza", "/disk/kgb2"]) == 0, "test kgb-std: depozitul pastrat");
    assert!(run(&["verifica", "/disk/kgb2"]) == 0, "test kgb-std: depozitul recitit");
    serial_println!("test: kgb-std: depozit scris de un program, recitit de altul");
    serial_println!("{}", fs::flush_all());
    serial_println!("test: kgb-std OK");
}

/// P6-TUF-89 step 6: spreadsheets with crates.io crates unchanged over the real std (`/bin/calc-std`): calamine reads
/// an .xlsx and an .ods made on the host, rust_xlsxwriter writes /disk/calc-std.xlsx, then another process reads it again.
/// tools/after-calc-std.sh then runs fsck.fat and reads the written file from Linux.
#[cfg(feature = "test-calc-std")]
fn test_calc_std() {
    let run = |args: &[&str]| -> i64 {
        let mut all = alloc::vec!["calc-std"];
        all.extend_from_slice(args);
        let id = proc::spawn_path("/bin/calc-std", &all).expect("test: /bin/calc-std");
        proc::wait(id)
    };
    assert!(run(&[]) == 0, "test calc-std: foile de calcul cu std");
    assert!(run(&["verifica", "/disk/calc-std.xlsx"]) == 0, "test calc-std: foaia recitita");
    serial_println!("test: calc-std: foi de calcul citite si scrise in OS, cu std");
    serial_println!("{}", fs::flush_all());
    serial_println!("test: calc-std OK");
}

/// P6-TUF-89 step 6b: a PDF made in the OS by typst (`/bin/pdf-std`, crates.io over the real std) from
/// /disk/doc/factura.typ with the OS's fonts; then a document that reads outside its folder is refused with a message,
/// not a crash. tools/after-pdf-std.sh then reads the PDF on Linux.
#[cfg(feature = "test-pdf-std")]
fn test_pdf_std() {
    let run = |args: &[&str]| -> i64 {
        let mut all = alloc::vec!["pdf-std"];
        all.extend_from_slice(args);
        let id = proc::spawn_path("/bin/pdf-std", &all).expect("test: /bin/pdf-std");
        proc::wait(id)
    };
    assert!(run(&[]) == 0, "test pdf-std: documentul PDF");
    serial_println!("test: pdf-std: PDF facut in OS de typst, cu std");
    assert!(run(&["/disk/doc/iesire.typ", "/disk/iesire.pdf"]) == 1, "test pdf-std: citirea din afara dosarului");
    assert!(fs::kind("/disk/iesire.pdf").is_err(), "test pdf-std: PDF scris dupa o eroare");
    serial_println!("test: pdf-std: fisier din afara dosarului refuzat");
    serial_println!("{}", fs::flush_all());
    serial_println!("test: pdf-std OK");
}

/// P6-TUF-95 (plan 5.1-5.3): the tests of Adrian's K.G.B. document modules (sheets with formulas, PDF with
/// annotations and forms, .docx models and their PDF, extraction) run in the OS by `/bin/office-std` (real std), on the
/// K.G.B. test files the scenario puts on the disk (tests/disk/office-std). tools/after-office-std.sh then checks the disk.
#[cfg(feature = "test-office-std")]
fn test_office_std() {
    let run = |args: &[&str]| -> i64 {
        let mut all = alloc::vec!["office-std"];
        all.extend_from_slice(args);
        let id = proc::spawn_path("/bin/office-std", &all).expect("test: /bin/office-std");
        proc::wait(id)
    };
    assert!(run(&[]) == 0, "test office-std: testele modulelor de documente");
    serial_println!("test: office-std: modulele K.G.B. de documente trec in OS, cu std");
    assert!(run(&["pastreaza", "/disk/office"]) == 0, "test office-std: fisierele scrise prin module");
    assert!(run(&["verifica", "/disk/office"]) == 0, "test office-std: fisierele recitite");
    serial_println!("test: office-std: foaie cu formule, .docx, PDF si PDF cu stampila scrise si recitite");
    serial_println!("{}", fs::flush_all());
    serial_println!("test: office-std OK");
}

/// P6-TUF-122 (lab row L1, plan 5.2), scenario `foi`: the K.G.B. test workbooks (`office/kgb/testdata/etapa3/files/xlsx`,
/// on the test disk in /disk/foi) opened and saved through kgb-sheets' save path in the OS: the 6 good ones keep every
/// value, formula and package part; the 4 broken ones are refused (office-std `foi`, P6-TUF-122).
#[cfg(feature = "test-foi")]
fn test_sheets_round_trip() {
    let id = proc::spawn_path("/bin/office-std", &["office-std", "foi", "/disk/foi", "/disk/foi-salvate"]).expect("test: /bin/office-std");
    let code = proc::wait(id);
    assert!(code == 0, "test foi: o foaie se schimba la salvare (cod {})", code);
    serial_println!("{}", fs::flush_all());
    serial_println!("test: foi OK");
}

/// P6-TUF-81: the guest mode (on from the very start in this build) writes nothing on the test disk nor on the stick,
/// not through the files and not straight through the drivers; memory (`/acasa`) works. tools/after-musafir.sh then checks
/// that both disk images are byte for byte the ones QEMU started with.
#[cfg(feature = "test-musafir")]
fn test_guest() {
    use fs::FsError;
    assert!(acasa::guest(), "test musafir: modul nu e pornit");
    let home = alloc::string::String::from_utf8_lossy(&fs::read_all(acasa::FILE).unwrap_or_default()).into_owned();
    assert!(home.contains("radacina = /acasa\n") && home.contains("musafir = da"), "test musafir: acasa.txt: {:?}", home);
    serial_println!("test: musafir: acasa = memoria (/acasa)");
    let mut tried = 0;
    for root in ["/disk", "/usb"] {
        assert!(fs::kind(root).is_ok(), "test musafir: {} nu e montat", root);
        assert!(fs::read_all(&alloc::format!("{}/cyber.rw", root)).is_ok(), "test musafir: {} nu se citeste", root);
        let f = alloc::format!("{}/musafir.txt", root);
        assert!(fs::create(&f, fs::Kind::File) == Err(FsError::ReadOnly), "test musafir: create pe {}", root);
        assert!(fs::write(&alloc::format!("{}/cyber.rw", root), 0, b"X") == Err(FsError::ReadOnly), "test musafir: write pe {}", root);
        assert!(fs::remove(&alloc::format!("{}/cyber.rw", root)) == Err(FsError::ReadOnly), "test musafir: remove pe {}", root);
        assert!(fs::rename(&alloc::format!("{}/cyber.rw", root), &alloc::format!("{}/altul.rw", root)) == Err(FsError::ReadOnly), "test musafir: rename pe {}", root);
        assert!(!fs::vfs::writable(root), "test musafir: {} apare cu scriere", root);
        tried += 4;
    }
    serial_println!("test: musafir: {} scrieri prin fisiere pe /disk si /usb, toate refuzate (doar citire)", tried);
    let (disks, refused) = block::try_raw_writes();
    assert!(disks >= 2 && refused == disks, "test musafir: scrieri direct pe disc: {} din {} refuzate", refused, disks);
    serial_println!("test: musafir: scriere direct prin driver pe {} discuri: toate refuzate", disks);
    let f = "/acasa/documente/nota.txt";
    fs::create(f, fs::Kind::File).expect("test musafir: /acasa");
    fs::write(f, 0, b"doar in memorie").expect("test musafir: scriere in /acasa");
    assert!(fs::read_all(f).unwrap_or_default() == b"doar in memorie", "test musafir: /acasa citit inapoi");
    serial_println!("test: musafir: in memorie (/acasa) se scrie normal");
    assert!(seif::open(b"orice") == Err(seif::Error::Guest), "test musafir: seiful");
    let id = proc::spawn_path("/bin/gh-trimite", &["gh-trimite", "--rapoarte"]).expect("test musafir: gh-trimite");
    assert!(proc::wait(id) == 1, "test musafir: gh-trimite a incercat sa trimita");
    serial_println!("test: musafir: seiful nu se deschide, nimic nu se trimite");
    serial_println!("{}", fs::flush_all());
    serial_println!("test: musafir OK");
}

#[cfg(feature = "test-setari-mutare")]
fn test_settings_move() {
    use alloc::string::String;
    use drivers::keyboard::{Key, push_key};
    use input::{MouseEvent, push_mouse};
    const CFG: &str = "/disk/config/settings.toml";
    let _ = fs::create("/disk/config", fs::Kind::Dir);
    let put = |p: &str, data: &[u8]| {
        let _ = fs::remove(p);
        fs::create(p, fs::Kind::File).expect("test: fisier nou");
        fs::write(p, 0, data).expect("test: scriere");
    };
    let read = |p: &str| String::from_utf8_lossy(&fs::read_all(p).unwrap_or_default()).into_owned();
    let run = |prog: &str, args: &[&str]| -> i64 {
        let mut all = alloc::vec![prog];
        all.extend_from_slice(args);
        let id = proc::spawn_path(&alloc::format!("/bin/{}", prog), &all).expect("test: program");
        proc::wait(id)
    };
    // This computer: a few settings, a secret, a picture.
    put(CFG, b"# setari de proba\ntema = \"luminos\"\ntastatura = \"ro\"\nfus_orar = \"+2\"\nnume = \"Ana\"\ngithub_token = \"nu-pleaca\"\n");
    assert!(run("profil", &["poza", "/ajutor/capturi/fisiere.png"]) == 0, "test setari mutare: poza de profil");
    let bmp = fs::read_all("/disk/config/profil.bmp").unwrap_or_default();
    assert!(run("settings", &["export", "/disk/export.txt"]) == 0, "test setari mutare: export");
    let export = read("/disk/export.txt");
    assert!(export.starts_with("# Setari Cyber Universe - export v1\n"), "test setari mutare: antetul: {:?}", export.get(..80));
    assert!(export.contains("tema = \"luminos\"") && export.contains("poza_profil = \""), "test setari mutare: exportul nu are setarile sau poza");
    assert!(!export.contains("token") && !export.contains("nu-pleaca"), "test setari mutare: secretul a iesit in export");
    serial_println!("test: setari mutare: export {} octeti, fara secrete", export.len());
    // "The other computer": other values, no picture.
    put(CFG, b"tema = \"intunecat\"\ntastatura = \"us\"\nputere = \"economic\"\ngithub_token = \"al-lui\"\n");
    let _ = fs::remove("/disk/config/profil.bmp");
    assert!(run("settings", &["verifica", "/disk/export.txt"]) == 0, "test setari mutare: verifica");
    assert!(read(CFG).contains("tema = \"intunecat\""), "test setari mutare: verifica a schimbat ceva");
    assert!(run("settings", &["import", "/disk/export.txt"]) == 0, "test setari mutare: import");
    let now = read(CFG);
    for want in ["tema = \"luminos\"", "tastatura = \"ro\"", "fus_orar = \"+2\"", "nume = \"Ana\"", "putere = \"economic\"", "github_token = \"al-lui\""] {
        assert!(now.contains(want), "test setari mutare: dupa import lipseste {}: {:?}", want, now);
    }
    assert!(read("/disk/config/settings.toml.inainte-import").contains("tema = \"intunecat\""), "test setari mutare: copia veche");
    assert!(fs::read_all("/disk/config/profil.bmp").unwrap_or_default() == bmp, "test setari mutare: poza nu s-a intors la fel");
    serial_println!("test: setari mutare: import OK (contopit, copia veche, poza)");
    // Changed by hand (the check fails) and not ours: refused, nothing changes.
    put("/disk/stricat.txt", export.replace("luminos", "intunecat").as_bytes());
    assert!(run("settings", &["import", "/disk/stricat.txt"]) == 1, "test setari mutare: fisierul schimbat nu e refuzat");
    put("/disk/strain.txt", b"tema = \"intunecat\"\n");
    assert!(run("settings", &["import", "/disk/strain.txt"]) == 1, "test setari mutare: fisierul strain nu e refuzat");
    assert!(read(CFG) == now, "test setari mutare: un import refuzat a schimbat setarile");
    serial_println!("test: setari mutare: refuzurile OK");
    // The window: Exporta, then (after a change) Importa twice.
    let top_named = |name: &str| -> Option<u64> {
        let (owner, _) = ui::top_window()?;
        proc::list().into_iter().find(|(id, n)| *id == owner && n == name).map(|(id, _)| id)
    };
    let wait_for = |what: &str, ok: &dyn Fn() -> bool| {
        let deadline = arch::x86_64::apic::ticks() + 20 * arch::x86_64::apic::HZ;
        while !ok() {
            assert!(arch::x86_64::apic::ticks() < deadline, "test setari mutare: {}", what);
            sched::sleep_ms(50);
        }
    };
    // The first search hit's button ("Exporta" / "Importa"): row 0 of the list.
    let press = || {
        let (_, (sx, sy)) = ui::top_window().expect("test: fara fereastra");
        let (cx, cy) = ui::cursor().expect("test: serverul grafic nu merge");
        let (x, y) = (sx + 650, sy + 80 + 19);
        push_mouse(MouseEvent { dx: (x as isize - cx as isize) as i16, dy: (y as isize - cy as isize) as i16, buttons: 0 });
        push_mouse(MouseEvent { dx: 0, dy: 0, buttons: 1 });
        push_mouse(MouseEvent { dx: 0, dy: 0, buttons: 0 });
        sched::sleep_ms(1500);
    };
    let _ = fs::remove("/disk/setari-cyber.txt");
    let win = proc::spawn_path("/bin/settings", &["settings", "exporta"]).expect("test: /bin/settings");
    wait_for("setarile nu pornesc", &|| top_named("settings").is_some());
    sched::sleep_ms(800);
    press();
    assert!(read("/disk/setari-cyber.txt").contains("tema = \"luminos\""), "test setari mutare: butonul Exporta");
    push_key(Key::Escape);
    sched::sleep_ms(300);
    push_key(Key::Escape);
    assert!(proc::wait(win) == 0, "test setari mutare: fereastra nu iese cu 0");
    put(CFG, b"tema = \"intunecat\"\ntastatura = \"us\"\n");
    let win = proc::spawn_path("/bin/settings", &["settings", "importa"]).expect("test: /bin/settings");
    wait_for("setarile nu pornesc", &|| top_named("settings").is_some());
    sched::sleep_ms(800);
    press();
    assert!(read(CFG).contains("tema = \"intunecat\""), "test setari mutare: prima apasare a importat");
    serial_println!("MUTARE: captura");
    sched::sleep_ms(1500);
    press();
    assert!(read(CFG).contains("tema = \"luminos\""), "test setari mutare: Sigur? nu a importat");
    push_key(Key::Escape);
    sched::sleep_ms(300);
    push_key(Key::Escape);
    assert!(proc::wait(win) == 0, "test setari mutare: fereastra nu iese cu 0");
    serial_println!("test: setari mutare OK");
}

/// P6-TUF-75, scenario `cautare-globala`: the launcher finds programs, settings, manual pages and files (the names
/// index made by `cauta` on the test disk of `cauta`), and Enter opens each kind where it belongs: a file with its
/// program, a setting in Settings, a page in Help, the last row in Search. Screenshot: "fisiere" in every group.
#[cfg(feature = "test-cautare-globala")]
fn test_global_search() {
    use drivers::keyboard::{Key, push_key};
    let wait_for = |what: &str, ok: &dyn Fn() -> bool| {
        let deadline = arch::x86_64::apic::ticks() + 20 * arch::x86_64::apic::HZ;
        while !ok() {
            assert!(arch::x86_64::apic::ticks() < deadline, "test cautare globala: {}", what);
            sched::sleep_ms(20);
        }
    };
    let top_named = |name: &str| -> Option<u64> {
        let (owner, _) = ui::top_window()?;
        proc::list().into_iter().find(|(id, n)| *id == owner && n == name).map(|(id, _)| id)
    };
    let id = proc::spawn_path("/bin/cauta", &["cauta", "nume", "cozonac"]).expect("test: /bin/cauta");
    assert!(proc::wait(id) == 0, "test cautare globala: cauta nu face indexul");
    // One launcher per query; `downs` presses of Down, then Enter; `opened` must come to the front.
    let open = |query: &str, downs: usize, opened: &str| {
        let launcher = proc::spawn_path("/bin/lansator", &["lansator", query]).expect("test: /bin/lansator");
        wait_for("lansatorul nu porneste", &|| ui::top_window().is_some_and(|(o, _)| o == launcher));
        sched::sleep_ms(300);
        for _ in 0..downs {
            push_key(Key::Down);
            sched::sleep_ms(100);
        }
        push_key(Key::Enter);
        assert!(proc::wait(launcher) == 0, "test cautare globala: lansatorul nu iese cu 0 dupa Enter");
        wait_for(opened, &|| top_named(opened).is_some());
        sched::sleep_ms(800);
        let id = top_named(opened).unwrap_or(0);
        proc::kill(id);
        proc::wait(id);
        sched::sleep_ms(300);
    };
    // Two files: the shorter path first (the sound), then the recipe, opened in the editor.
    open("cozonac", 1, "editor");
    // A setting (no program has the word): Settings with the entry.
    open("aranjament", 0, "settings");
    // A manual page: Help at that page.
    open("scurtaturi", 0, "ajutor");
    // Nothing anywhere: the only row looks in the content.
    open("craciun", 0, "cauta");
    // The screenshot: one word in every group.
    let launcher = proc::spawn_path("/bin/lansator", &["lansator", "fisiere"]).expect("test: /bin/lansator");
    wait_for("lansatorul nu porneste", &|| ui::top_window().is_some_and(|(o, _)| o == launcher));
    sched::sleep_ms(600);
    serial_println!("CAUTARE: captura");
    sched::sleep_ms(1500);
    push_key(Key::Escape);
    assert!(proc::wait(launcher) == 0, "test cautare globala: Esc nu inchide lansatorul");
    serial_println!("test: cautare globala OK");
}

/// P6-TUF-32, scenario `cauta`: instant search on the test disk (tests/disk/cauta: a letter, a recipe, a program, a
/// picture, a sound). By name (the program that opens each), by content without diacritics ("craciun" finds "Crăciun"),
/// several words, nothing; the second run reads the names index from /tmp. Then the launcher's Tab hands the typed text
/// to the search window (content page: screenshot).
#[cfg(feature = "test-cauta")]
fn test_search() {
    use drivers::keyboard::{Key, push_key};
    let run = |args: &[&str]| -> i64 {
        let id = proc::spawn_path("/bin/cauta", args).expect("test: /bin/cauta");
        proc::wait(id)
    };
    let wait_for = |what: &str, ok: &dyn Fn() -> bool| {
        let deadline = arch::x86_64::apic::ticks() + 20 * arch::x86_64::apic::HZ;
        while !ok() {
            assert!(arch::x86_64::apic::ticks() < deadline, "test cauta: {}", what);
            sched::sleep_ms(20);
        }
    };
    assert!(run(&["cauta", "nume", "cozonac"]) == 0, "test cauta: nume cozonac");
    assert!(run(&["cauta", "nume", "vacanta"]) == 0, "test cauta: nume vacanta");
    assert!(run(&["cauta", "nume", "documente"]) == 0, "test cauta: nume documente");
    assert!(run(&["cauta", "continut", "craciun"]) == 0, "test cauta: continut craciun");
    assert!(run(&["cauta", "continut", "cozonac"]) == 0, "test cauta: continut cozonac");
    assert!(run(&["cauta", "continut", "cozonac", "pufos"]) == 0, "test cauta: continut cozonac pufos");
    assert!(run(&["cauta", "nume", "zzzz"]) == 1, "test cauta: zzzz nu iese cu 1");
    serial_println!("test: cauta din terminal OK");
    let launcher = proc::spawn_path("/bin/lansator", &["lansator", "cozonac"]).expect("test: /bin/lansator");
    wait_for("lansatorul nu porneste", &|| ui::top_window().is_some_and(|(o, _)| o == launcher));
    sched::sleep_ms(300);
    push_key(Key::Tab);
    assert!(proc::wait(launcher) == 0, "test cauta: lansatorul nu iese cu 0 dupa Tab");
    wait_for("fereastra de cautare nu porneste", &|| ui::top_window().is_some_and(|(o, _)| o != launcher));
    let (search, _) = ui::top_window().unwrap();
    sched::sleep_ms(500);
    push_key(Key::Tab);
    sched::sleep_ms(1500);
    serial_println!("CAUTA: captura");
    sched::sleep_ms(1500);
    push_key(Key::Escape);
    sched::sleep_ms(200);
    push_key(Key::Escape);
    assert!(proc::wait(search) == 0, "test cauta: fereastra nu iese cu 0");
    serial_println!("test: cauta OK");
}

#[cfg(feature = "test-revenire-aleasa")]
fn test_swap_with_old() {
    use drivers::keyboard::{Key, push_key};
    let wait_for = |what: &str, secs: u64, ok: &dyn Fn() -> bool| {
        let deadline = arch::x86_64::apic::ticks() + secs * arch::x86_64::apic::HZ;
        while !ok() {
            assert!(arch::x86_64::apic::ticks() < deadline, "test revenire aleasa: {}", what);
            sched::sleep_ms(50);
        }
    };
    let put = |p: &str, data: &[u8]| {
        let _ = fs::remove(p);
        fs::create(p, fs::Kind::File).expect("test: fisier nou");
        fs::write(p, 0, data).expect("test: scriere");
    };
    let get = |p: &str| fs::read_all(p).unwrap_or_default();
    // The test stick has data files only: a running version is laid out as on a Release stick (the kernel 300 KiB).
    let _ = fs::create("/usb/boot", fs::Kind::Dir);
    let big: alloc::vec::Vec<u8> = (0..300 * 1024u32).map(|i| (i * 31 ^ i >> 9) as u8).collect();
    put("/usb/boot/kernel", &big);
    put("/usb/boot/initrd.tar", b"initrd NOU");
    let _ = fs::create("/usb/boot/vechi", fs::Kind::Dir);
    put("/usb/boot/vechi/kernel", b"nucleu VECHI");
    put("/usb/boot/vechi/initrd.tar", b"initrd VECHI");
    put("/usb/boot/vechi/VERSIUNE", b"os-1 vechi\n");
    let (kernel, initrd, version) = (get("/usb/boot/kernel"), get("/usb/boot/initrd.tar"), get("/usb/VERSIUNE"));
    assert!(!kernel.is_empty() && !initrd.is_empty(), "test: stickul de test nu are nucleu sau initrd");
    let about = proc::spawn_path("/bin/despre", &["despre"]).expect("test: /bin/despre");
    wait_for("Despre sistem nu porneste", 10, &|| ui::top_window().is_some_and(|(o, _)| o == about));
    sched::sleep_ms(300);
    let twice = || {
        push_key(Key::Char('v'));
        sched::sleep_ms(200);
        push_key(Key::Char('v'));
    };
    twice();
    wait_for("versiunea veche nu a venit pe loc", 120, &|| get("/usb/VERSIUNE") == b"os-1 vechi\n");
    assert!(get("/usb/boot/kernel") == b"nucleu VECHI" && get("/usb/boot/initrd.tar") == b"initrd VECHI", "test: fisierele vechi nu sunt pe loc");
    assert!(get("/usb/boot/vechi/kernel") == kernel && get("/usb/boot/vechi/initrd.tar") == initrd, "test: versiunea de acum nu e pastrata");
    assert!(versiune::restart_needed().is_some(), "test: nu cere repornire dupa schimb");
    sched::sleep_ms(1000);
    // Refused while a centre test list is on the stick.
    let _ = fs::create("/usb/auto", fs::Kind::Dir);
    put("/usb/auto/teste.txt", b"hw\n");
    twice();
    sched::sleep_ms(3000);
    assert!(get("/usb/VERSIUNE") == b"os-1 vechi\n", "test: schimbul nu a fost refuzat cu auto/teste.txt");
    fs::remove("/usb/auto/teste.txt").expect("test: auto/teste.txt");
    serial_println!("REVENIRE: captura");
    sched::sleep_ms(1500); // the harness saves the screen now (the refusal in the status line)
    twice();
    wait_for("versiunea de acum nu s-a intors", 120, &|| get("/usb/VERSIUNE") == version);
    assert!(get("/usb/boot/kernel") == kernel && get("/usb/boot/initrd.tar") == initrd, "test: nucleul sau initrd nu s-au intors identic");
    assert!(get("/usb/boot/vechi/VERSIUNE") == b"os-1 vechi\n", "test: versiunea veche nu e iar de rezerva");
    sched::sleep_ms(1000);
    push_key(Key::Char('q'));
    assert!(proc::wait(about) == 0, "despre nu a iesit cu 0");
    info!("test: revenire aleasa OK (schimb, refuz cu auto/teste.txt, schimb inapoi identic)");
}

/// P6-TUF-09: the monitor's graphs fill with one sample a second; a program is stopped with the "Opreste" button.
#[cfg(feature = "test-monitor")]
fn test_monitor_graphs() {
    use input::{MouseEvent, push_mouse};
    let wait_for = |what: &str, ok: &dyn Fn() -> bool| {
        let deadline = arch::x86_64::apic::ticks() + 10 * arch::x86_64::apic::HZ;
        while !ok() {
            assert!(arch::x86_64::apic::ticks() < deadline, "test monitor: {}", what);
            sched::sleep_ms(10);
        }
    };
    let click = |x: usize, y: usize| {
        let (cx, cy) = ui::cursor().expect("test: serverul grafic nu merge");
        push_mouse(MouseEvent { dx: (x as isize - cx as isize) as i16, dy: (y as isize - cy as isize) as i16, buttons: 0 });
        push_mouse(MouseEvent { dx: 0, dy: 0, buttons: 1 });
        push_mouse(MouseEvent { dx: 0, dy: 0, buttons: 0 });
        sched::sleep_ms(250);
    };
    let top_is = |id: u64| ui::top_window().is_some_and(|(o, _)| o == id);
    let demo = proc::spawn_path("/bin/demo", &["demo"]).expect("test: demo");
    wait_for("demo nu porneste", &|| top_is(demo));
    let monitor = proc::spawn_path("/bin/monitor", &["monitor"]).expect("test: monitor");
    wait_for("monitorul nu porneste", &|| top_is(monitor));
    // Some work for the processor graph: a thread that counts for two seconds.
    let busy = sched::spawn(|| {
        let end = arch::x86_64::apic::ticks() + 2 * arch::x86_64::apic::HZ;
        let mut n = 0u64;
        while arch::x86_64::apic::ticks() < end {
            n = core::hint::black_box(n.wrapping_add(1));
        }
    });
    sched::sleep_ms(6000);
    let _ = busy;
    let (_, (mx, my)) = ui::top_window().unwrap();
    click(mx + 40, my + 60 + 10); // row 0 = demo
    serial_println!("MONITOR: captura");
    sched::sleep_ms(1500); // the harness saves the screen now (graphs, demo selected, the Opreste button)
    click(mx + 330 + 40, my + 284 + 11); // "Opreste", under the graphs
    assert!(proc::wait(demo) == syscall::EXIT_KILLED, "demo nu a fost oprit cu butonul");
    drivers::keyboard::push_key(drivers::keyboard::Key::Char('q'));
    assert!(proc::wait(monitor) == 0, "monitorul nu a iesit cu 0");
    info!("test: monitorul cu grafice OK (masuratori la o secunda, oprire cu butonul)");
}

/// The editor gets real key presses from QEMU (letters, Enter, arrows, Home, End, Backspace, Delete,
/// Shift, Ctrl+S, Ctrl+Q) and saves a new file; the settings app saves a time zone and a layout
/// (simulated clicks); the file manager opens a text file in the editor.
#[cfg(feature = "test-editor")]
fn test_editor_and_settings() {
    use drivers::keyboard::{Key, push_key};
    use input::{MouseEvent, push_mouse};
    let wait_for = |what: &str, ok: &dyn Fn() -> bool| {
        let deadline = arch::x86_64::apic::ticks() + 10 * arch::x86_64::apic::HZ;
        while !ok() {
            assert!(arch::x86_64::apic::ticks() < deadline, "test editor: {}", what);
            sched::sleep_ms(10);
        }
    };
    let click = |x: usize, y: usize| {
        let (cx, cy) = ui::cursor().expect("test: serverul grafic nu merge");
        push_mouse(MouseEvent { dx: (x as isize - cx as isize) as i16, dy: (y as isize - cy as isize) as i16, buttons: 0 });
        push_mouse(MouseEvent { dx: 0, dy: 0, buttons: 1 });
        push_mouse(MouseEvent { dx: 0, dy: 0, buttons: 0 });
        sched::sleep_ms(250);
    };
    let key = |k: Key| {
        push_key(k);
        sched::sleep_ms(250);
    };
    let top_is = |id: u64| ui::top_window().is_some_and(|(o, _)| o == id);

    let editor = proc::spawn_path("/bin/editor", &["editor", "/disk/nou.txt"]).expect("test: editor");
    wait_for("editorul nu porneste", &|| top_is(editor));
    sched::sleep_ms(200);
    serial_println!("TASTATURA: astept taste");
    assert!(proc::wait(editor) == 0, "editorul nu a iesit cu 0");
    let text = fs::read_all("/disk/nou.txt").expect("test: /disk/nou.txt lipseste");
    assert!(text == b"sal!\nolume", "continut salvat: {:?}", core::str::from_utf8(&text));

    let settings = proc::spawn_path("/bin/settings", &["settings"]).expect("test: settings");
    wait_for("setarile nu pornesc", &|| top_is(settings));
    sched::sleep_ms(200);
    let (_, (sx, sy)) = ui::top_window().unwrap();
    // P6-TUF-13: the panel "Ceas si limba": row 0 = time zone (+ at x 664..704), row 1 = layout, Salveaza at the bottom.
    click(sx + 684, sy + 99); // +
    click(sx + 684, sy + 99); // +
    click(sx + 650, sy + 149); // keyboard layout
    click(sx + 637, sy + 409); // save
    wait_for("setarile nu s-au salvat", &|| {
        fs::read_all("/disk/config/settings.toml").is_ok_and(|t| {
            let t = alloc::string::String::from_utf8_lossy(&t).into_owned();
            t.contains("fus_orar = \"+2\"") && t.contains("tastatura = \"ro\"")
        })
    });
    key(Key::Escape);
    assert!(proc::wait(settings) == 0, "setarile nu au iesit cu 0");

    // Files: rows .., config/, docs/, pachete/, cyber.rw, nou.txt, ...: open nou.txt in the editor.
    let files = proc::spawn_path("/bin/files", &["files", "/disk"]).expect("test: files");
    wait_for("managerul de fisiere nu porneste", &|| top_is(files));
    sched::sleep_ms(200);
    let (_, (fx, fy)) = ui::top_window().unwrap();
    click(fx + 100, fy + 48 + 5 * 20 + 10);
    key(Key::Enter);
    wait_for("fisierul nu se deschide in editor", &|| ui::top_window().is_some_and(|(o, _)| o != files));
    key(Key::Ctrl('q'));
    wait_for("editorul deschis din fisiere nu se inchide", &|| top_is(files));
    key(Key::Char('q'));
    assert!(proc::wait(files) == 0, "files nu a iesit cu 0");
    wait_for("serverul grafic nu se opreste", &|| !ui::running());
    info!("test: editor si setari OK (taste reale, salvare, setari salvate, deschidere din fisiere)");
}

/// Phase 4 criterion: a module is installed and uninstalled from the interface. The harness moves the
/// real (emulated) mouse and clicks in the Modules app: select the package `salut.cum`, Install,
/// select the module, Start, Stop, Remove; the test then closes the app with `q`.
#[cfg(feature = "test-phase4")]
fn test_phase4() {
    let app = proc::spawn_path("/bin/modules", &["modules"]).expect("test: modules");
    let deadline = arch::x86_64::apic::ticks() + 10 * arch::x86_64::apic::HZ;
    while !ui::top_window().is_some_and(|(o, _)| o == app) {
        assert!(arch::x86_64::apic::ticks() < deadline, "test: aplicatia Module nu porneste");
        sched::sleep_ms(10);
    }
    let (_, origin) = ui::top_window().unwrap();
    // The harness's clicks are computed for this place (the window centred on a 1280 x 800 screen).
    assert!(origin == (380, 230) && ui::cursor() == Some((640, 400)), "fereastra Module la {:?}", origin);
    sched::sleep_ms(300);
    serial_println!("TASTATURA: astept taste");
    // Installed (the folder appears), then removed (it disappears) by the clicks.
    let deadline = arch::x86_64::apic::ticks() + 20 * arch::x86_64::apic::HZ;
    let mut seen = false;
    loop {
        let present = fs::kind("/disk/modules/salut").is_ok();
        seen |= present;
        if seen && !present && !modmgr::is_running("salut") {
            break;
        }
        assert!(arch::x86_64::apic::ticks() < deadline, "test: modulul nu a fost instalat si sters din interfata");
        sched::sleep_ms(50);
    }
    sched::sleep_ms(300);
    serial_println!("PHASE4: captura");
    sched::sleep_ms(1500); // the harness saves the screen now
    drivers::keyboard::push_key(drivers::keyboard::Key::Char('q'));
    assert!(proc::wait(app) == 0, "aplicatia Module nu a iesit cu 0");
    assert!(modmgr::installed().is_ok_and(|l| l.is_empty()), "au ramas module instalate");
    info!("test: Faza 4 OK (modul instalat, pornit, oprit si sters din interfata, cu mouse-ul)");
}

/// The terminal window runs the shell: QEMU types `ls /bin`, `run hello` (its output must reach the
/// window), `mem` and `exit`. Then the desktop is started the way a normal boot starts it, and closed
/// with Escape.
#[cfg(feature = "test-terminal")]
fn test_terminal() {
    let threads_before = sched::alive();
    let app = proc::spawn_path("/bin/terminal", &["terminal"]).expect("test: terminal");
    let deadline = arch::x86_64::apic::ticks() + 10 * arch::x86_64::apic::HZ;
    while !ui::top_window().is_some_and(|(o, _)| o == app) {
        assert!(arch::x86_64::apic::ticks() < deadline, "test: terminalul nu porneste");
        sched::sleep_ms(10);
    }
    sched::sleep_ms(300);
    serial_println!("TASTATURA: astept taste");
    assert!(proc::wait(app) == 0, "terminalul nu a iesit cu 0");
    let deadline = arch::x86_64::apic::ticks() + 5 * arch::x86_64::apic::HZ;
    while sched::alive() > threads_before || ui::running() {
        assert!(arch::x86_64::apic::ticks() < deadline, "shell-ul terminalului sau serverul grafic nu s-au oprit");
        sched::sleep_ms(10);
    }
    info!("test: terminal OK");

    // Start-up path of a normal boot: the desktop, closed here with Escape once its bar is drawn.
    sched::spawn(|| {
        let screen = |x: usize, y: usize| gfx::console::with_console(|c| c.as_mut().and_then(|c| c.framebuffer().pixel(x, y)));
        let h = ui::screen_size().map_or(0, |s| s.1);
        while screen(2, h - 2) != Some(0x0A1329) { // P6-660: the dark bar (tema DARK)
            sched::sleep_ms(20);
        }
        drivers::keyboard::push_key(drivers::keyboard::Key::Escape);
    });
    assert!(run_desktop(&["desktop"]), "desktopul nu a pornit");
    info!("test: desktop la pornire OK");
}

/// The same partition must also be found through an MBR (the disk image seen with a different sector 0).
#[cfg(feature = "test-disk")]
fn test_fat32_mbr() {
    // MBR: the same image, with sector 0 replaced by an MBR that points at the same partition.
    struct WithMbr(block::MemDisk, [u8; 512]);
    impl block::BlockDevice for WithMbr {
        fn sectors(&self) -> u64 {
            self.0.sectors()
        }
        fn read(&self, lba: u64, buf: &mut [u8]) -> Result<(), block::BlockError> {
            self.0.read(lba, buf)?;
            if lba == 0 {
                buf[..512].copy_from_slice(&self.1);
            }
            Ok(())
        }
    }
    let image = boot::file("disk.img").unwrap();
    let mut mbr = [0u8; 512];
    mbr[446 + 4] = 0x0C; // FAT32 (LBA)
    mbr[446 + 8..446 + 12].copy_from_slice(&2048u32.to_le_bytes());
    mbr[446 + 12..446 + 16].copy_from_slice(&(38u32 * 2048).to_le_bytes());
    mbr[510] = 0x55;
    mbr[511] = 0xAA;
    assert!(fs::mount_disk(alloc::boxed::Box::new(WithMbr(block::MemDisk::new(image), mbr)), "/mbr"), "MBR negasit");
    assert!(fs::read_all("/mbr/salut.txt").unwrap() == b"salut de pe disc\n", "citire prin MBR");
    info!("test: FAT32 OK (partitia gasita si prin GPT, si prin MBR)");
}

/// P6-10d: with -m 6G, ordinary allocations are pushed above 4 GiB (as on the 8 GB laptop), while a DMA block asked
/// for "below 4 GiB" must still come from below it and be contiguous.
#[cfg(feature = "test-high-dma")]
fn test_high_dma() {
    use mem::frame;
    assert!(frame::prefer_above_4g(), "test: nu exista memorie peste 4 GB (QEMU cu -m 6G?)");
    let f = frame::alloc_frame().expect("test: niciun cadru");
    assert!(f >= 1 << 32, "test: cadrul {:#x} nu e peste 4 GB", f);
    frame::free_frame(f);
    let block = frame::alloc_contiguous_below(128, 1 << 32).expect("test: niciun bloc de 128 cadre sub 4 GB");
    assert!(block + 128 * 4096 <= 1 << 32);
    // Contiguous: the next allocation of the same size does not overlap it.
    let other = frame::alloc_contiguous_below(128, 1 << 32).expect("test: al doilea bloc");
    assert!(other >= block + 128 * 4096 || other + 128 * 4096 <= block, "test: blocurile se suprapun");
    for b in [block, other] {
        (0..128).for_each(|k| frame::free_frame(b + k * 4096));
    }
    info!("test: alocari peste 4 GB (primul cadru {:#x}); bloc DMA de 128 cadre sub 4 GB la {:#x}", f, block);
}

/// Sends an ARP request for QEMU's virtual gateway (10.0.2.2, user networking; our address 10.0.2.15)
/// and waits for the answer: proves frames go out and come back through the network card.
#[cfg(feature = "test-net")]
fn test_network() {
    let gateway = [10u8, 0, 2, 2];
    let g = net::arp::resolve(gateway, 2000).expect("test: niciun raspuns ARP de la 10.0.2.2");
    info!("net: ARP: 10.0.2.2 este la {:02x}:{:02x}:{:02x}:{:02x}:{:02x}:{:02x}", g[0], g[1], g[2], g[3], g[4], g[5]);
    // Our answer to a ping: an echo request turned into a reply with a valid checksum.
    let request = net::icmp::echo(8, 7, 1, b"abc");
    assert!(net::checksum(&request) == 0, "suma de control ICMP gresita");
    let ms = net::icmp::ping(gateway, 1, 2000).expect("test: niciun raspuns la ping de la 10.0.2.2");
    info!("net: ping 10.0.2.2: raspuns in {} ms", ms);
}

/// Resolves names through the harness's DNS server (tools/dns-test-server.py, reached as 10.0.2.2:15353):
/// a direct answer, a CNAME followed by an A record, a name that does not exist, and an answer from the cache.
#[cfg(feature = "test-dns")]
fn test_dns() {
    use net::dns::{self, Error};
    assert!(net::wait_ready(5000), "test: DHCP nu a dat nicio adresa");
    let server = [10u8, 0, 2, 2];
    let (ip, cache) = dns::resolve_via(server, 15353, "test.cyber").expect("test: test.cyber nu s-a rezolvat");
    assert!(ip == [10, 1, 2, 3] && !cache, "test: test.cyber -> {:?}", ip);
    info!("net: DNS: test.cyber -> 10.1.2.3");
    let (ip, _) = dns::resolve_via(server, 15353, "Alias.Cyber.").expect("test: alias.cyber nu s-a rezolvat");
    assert!(ip == [10, 1, 2, 3], "test: alias.cyber -> {:?}", ip);
    info!("net: DNS: alias.cyber (CNAME) -> 10.1.2.3");
    assert!(dns::resolve_via(server, 15353, "lipsa.cyber") == Err(Error::NotFound), "test: lipsa.cyber trebuia sa lipseasca");
    info!("net: DNS: lipsa.cyber nu exista (corect)");
    assert!(dns::resolve_via(server, 15353, "test.cyber") == Ok(([10, 1, 2, 3], true)), "test: cache-ul nu a raspuns");
    info!("net: DNS: test.cyber din memorie");
    assert!(dns::resolve_via(server, 15353, "rau..nume") == Err(Error::BadName), "test: nume invalid acceptat");
    assert!(dns::resolve("10.0.2.2") == Ok(([10, 0, 2, 2], false)), "test: o adresa trebuie intoarsa direct");
}

/// TCP against the harness's web server (tools/before-tcp.sh: python's http.server, reached as 10.0.2.2:18080):
/// a small page, a 200 000-byte file with one received segment "lost" (out-of-order data kept and reassembled),
/// a request whose first transmission is "lost" (retransmission timer), and a refused connection.
#[cfg(feature = "test-tcp")]
fn test_tcp() {
    use net::tcp;
    assert!(net::wait_ready(5000), "test: DHCP nu a dat nicio adresa");
    let server = [10u8, 0, 2, 2];
    fn get(server: net::Ipv4, path: &str, lose_request: bool) -> (alloc::vec::Vec<u8>, u32) {
        let c = tcp::connect(server, 18080, 5000).expect("test: conexiunea TCP nu s-a deschis");
        if lose_request {
            tcp::DROP_NEXT_SEND.store(true, core::sync::atomic::Ordering::Relaxed);
        }
        let req = alloc::format!("GET {} HTTP/1.0\r\nHost: test\r\n\r\n", path);
        tcp::send(c, req.as_bytes(), 5000).expect("test: trimitere TCP");
        let mut all = alloc::vec::Vec::new();
        loop {
            let d = tcp::recv(c, 8192, 10_000).expect("test: primire TCP");
            if d.is_empty() {
                break;
            }
            all.extend_from_slice(&d);
        }
        let retransmits = tcp::retransmissions(c);
        tcp::close(c, 2000);
        let body = all.windows(4).position(|w| w == b"\r\n\r\n").map(|i| all[i + 4..].to_vec()).expect("test: raspuns HTTP fara antet");
        assert!(all.starts_with(b"HTTP/1.0 200"), "test: raspuns HTTP: {:?}", core::str::from_utf8(&all[..all.len().min(40)]));
        (body, retransmits)
    }
    let (small, _) = get(server, "/mic.txt", false);
    assert!(small == b"Salut de la serverul de test TCP\n", "test: mic.txt gresit");
    info!("tcp: GET /mic.txt -> {} octeti, text corect", small.len());

    tcp::DROP_RECV_AFTER.store(5, core::sync::atomic::Ordering::Relaxed);
    let start = arch::x86_64::apic::ticks();
    let (big, _) = get(server, "/mare.bin", false);
    let ms = (arch::x86_64::apic::ticks() - start) * 1000 / arch::x86_64::apic::HZ;
    assert!(big.len() == 200_000, "test: mare.bin are {} octeti", big.len());
    assert!(big.iter().enumerate().all(|(i, &b)| b == (i % 251) as u8), "test: continutul mare.bin difera");
    info!("tcp: GET /mare.bin -> 200000 octeti corecti, un segment pierdut si recuperat ({} ms)", ms);

    let (again, retransmits) = get(server, "/mic.txt", true);
    assert!(again == small && retransmits >= 1, "test: retransmisia ({} retransmisii)", retransmits);
    info!("tcp: cererea pierduta a fost retrimisa ({} retransmisie)", retransmits);

    assert!(tcp::connect(server, 18081, 3000) == Err(tcp::Error::Refused), "test: portul inchis trebuia refuzat");
    info!("tcp: port inchis -> conexiune refuzata (corect)");
}

/// The remote console (P6-49, F2). The harness's client (tools/remote-test.py, started by tools/before-remote.sh)
/// connects through QEMU's port forward: three wrong keys, the pause, the right key, allowed and refused commands,
/// then `remote opreste` from the session. Here: no key -> no start; key on the disk -> start; wait until the client
/// has stopped the service.
#[cfg(feature = "test-remote")]
fn test_remote() {
    use net::remote;
    remote::self_test();
    assert!(proc::rights::is_secret("/disk/remote.cheie"), "test: remote.cheie trebuie sa fie fisier secret");
    assert!(net::wait_ready(5000), "test: DHCP nu a dat nicio adresa");
    fs::rename("/disk/remote.cheie", "/disk/remote.ascuns").expect("test: cheia de test lipseste de pe disc");
    match remote::start(remote::PORT_DEFAULT) {
        Err(msg) if msg.contains("lipseste cheia") => info!("{}", msg),
        other => panic!("test: remote a pornit fara cheie: {:?}", other),
    }
    fs::rename("/disk/remote.ascuns", "/disk/remote.cheie").expect("test: cheia inapoi");
    // Written before the service listens: the harness's client may connect as soon as it does (P6-82).
    info!("test: remote: astept clientul");
    // The disk also has `remote.porneste` (tools/before-remote.sh): the boot-time start, as in the virtual machine.
    remote::start_if_asked();
    let deadline = arch::x86_64::apic::ticks() + 10 * arch::x86_64::apic::HZ;
    while !remote::running() {
        assert!(arch::x86_64::apic::ticks() < deadline, "test: pornirea automata nu a pornit serviciul");
        sched::sleep_ms(20);
    }
    assert!(remote::start(remote::PORT_DEFAULT).is_err(), "test: al doilea start trebuia refuzat");
    let deadline = arch::x86_64::apic::ticks() + 50 * arch::x86_64::apic::HZ;
    while remote::running() {
        assert!(arch::x86_64::apic::ticks() < deadline, "test: clientul nu a oprit serviciul ({})", remote::status());
        sched::sleep_ms(100);
    }
    info!("test: remote: serviciul oprit din sesiune; {}", remote::status());
}

/// The remote screen (P6-399, C-189 step 2). The harness's client (tools/telecomanda-test.py, started by
/// tools/before-telecomanda.sh) connects through QEMU's port forward: three wrong keys, the pause, then the right key:
/// the whole screen, a check (its copy = the screen here), new text on the screen, only the changed tiles, a second
/// check, then `gata`. Here: no key -> no start; key on the disk -> start; write text while the client watches.
#[cfg(feature = "test-telecomanda")]
fn test_telecomanda() {
    use net::telecomanda as t;
    t::self_test();
    assert!(proc::rights::is_secret("/disk/telecomanda.cheie"), "test: telecomanda.cheie trebuie sa fie fisier secret");
    assert!(net::wait_ready(5000), "test: DHCP nu a dat nicio adresa");
    fs::rename("/disk/telecomanda.cheie", "/disk/telecomanda.ascuns").expect("test: cheia de test lipseste de pe disc");
    match t::start(t::PORT_DEFAULT) {
        Err(msg) if msg.contains("lipseste cheia") => info!("{}", msg),
        other => panic!("test: telecomanda a pornit fara cheie: {:?}", other),
    }
    fs::rename("/disk/telecomanda.ascuns", "/disk/telecomanda.cheie").expect("test: cheia inapoi");
    info!("test: telecomanda: astept clientul");
    t::start(t::PORT_DEFAULT).expect("test: telecomanda nu a pornit");
    assert!(t::start(t::PORT_DEFAULT).is_err(), "test: al doilea start trebuia refuzat");
    // While someone watches, write a few lines on the screen (the console), so the client sees tiles change.
    let deadline = arch::x86_64::apic::ticks() + 90 * arch::x86_64::apic::HZ;
    while !t::watching() {
        assert!(arch::x86_64::apic::ticks() < deadline, "test: clientul nu s-a uitat ({})", t::status());
        sched::sleep_ms(50);
    }
    // After its first check, not after a time: on a loaded machine the check may come later than any fixed pause.
    while t::CHECKS.load(core::sync::atomic::Ordering::Acquire) == 0 {
        assert!(arch::x86_64::apic::ticks() < deadline, "test: clientul nu a cerut verificarea ({})", t::status());
        sched::sleep_ms(50);
    }
    sched::sleep_ms(300);
    for i in 0..5 {
        gfx::console::_print(format_args!("TELECOMANDA: rand nou pe ecran {} ABCDEFGHIJKLMNOPQRSTUVWXYZ\n", i));
    }
    info!("test: telecomanda: am scris 5 randuri pe ecran");
    // Step 4: the client asks for control, reads the one-time password, types a line and moves the mouse.
    while !t::controlling() {
        assert!(arch::x86_64::apic::ticks() < deadline, "test: clientul nu a luat controlul ({})", t::status());
        sched::sleep_ms(50);
    }
    info!("test: telecomanda: {}", t::status());
    let mut typed = alloc::string::String::new();
    loop {
        assert!(arch::x86_64::apic::ticks() < deadline, "test: tastele nu au ajuns (pana acum: {:?})", typed);
        match drivers::keyboard::read_key() {
            Some(drivers::keyboard::Key::Enter) => break,
            Some(drivers::keyboard::Key::Char(c)) => typed.push(c),
            Some(other) => panic!("test: tasta neasteptata {:?}", other),
            None => sched::sleep_ms(20),
        }
    }
    assert_eq!(typed, "salut de pe telefon ăîșțâ", "test: textul tastat de la distanta");
    let m = loop {
        assert!(arch::x86_64::apic::ticks() < deadline, "test: mouse-ul nu a ajuns");
        match input::read_mouse() {
            Some(m) => break m,
            None => sched::sleep_ms(20),
        }
    };
    assert_eq!((m.dx, m.dy, m.buttons), (5, -3, 1), "test: mouse-ul de la distanta");
    info!("test: telecomanda: tastele si mouse-ul au ajuns: {:?}, mouse {} {} {}", typed, m.dx, m.dy, m.buttons);
    // A board command starts: control goes away at once, and is refused until it ends.
    {
        let _board = t::board_busy();
        info!("test: telecomanda: placa ocupata (comanda de placa simulata)");
        while t::controlling() {
            assert!(arch::x86_64::apic::ticks() < deadline, "test: controlul nu s-a oprit cat placa e ocupata");
            sched::sleep_ms(50);
        }
        info!("test: telecomanda: controlul oprit cat placa e ocupata");
        sched::sleep_ms(4000);
    }
    info!("test: telecomanda: placa libera");
    while t::watching() {
        assert!(arch::x86_64::apic::ticks() < deadline, "test: clientul nu a terminat ({})", t::status());
        sched::sleep_ms(100);
    }
    assert!(t::stop(), "test: serviciul trebuia sa mearga");
    while t::running() {
        assert!(arch::x86_64::apic::ticks() < deadline, "test: serviciul nu s-a oprit");
        sched::sleep_ms(50);
    }
    info!("test: telecomanda: gata; {}", t::status());
}

/// The remote screen's new frames (C-211, T1). tools/telecomanda-cec3-test.py is the page: three sessions, one after another.
/// Here only the screen changes all the time (a line of text every 0.7 s; at the bottom the text also scrolls).
#[cfg(feature = "test-telecomanda-cec3")]
fn test_telecomanda_cec3() {
    use net::telecomanda as t;
    assert!(net::wait_ready(5000), "test: DHCP nu a dat nicio adresa");
    t::start(t::PORT_DEFAULT).expect("test: telecomanda nu a pornit");
    let deadline = arch::x86_64::apic::ticks() + 300 * arch::x86_64::apic::HZ;
    let mut line = 0;
    while t::watching() || !t::status().contains("sesiuni: 3;") {
        assert!(arch::x86_64::apic::ticks() < deadline, "test: clientul nu a terminat ({})", t::status());
        gfx::console::_print(format_args!("CEC3: rand {} pe ecran, abcdefghijklmnopqrstuvwxyz\n", line));
        line += 1;
        sched::sleep_ms(700);
    }
    assert!(!t::controlling(), "test: controlul a ramas pornit dupa sesiune");
    assert!(t::stop(), "test: serviciul trebuia sa mearga");
    while t::running() {
        assert!(arch::x86_64::apic::ticks() < deadline, "test: serviciul nu s-a oprit");
        sched::sleep_ms(50);
    }
    info!("test: telecomanda-cec3: 3 sesiuni, {} randuri scrise pe ecran OK", line);
}

/// The remote screen's mouse, key and text rows (C-211, T2) on real windows. tools/telecomanda-intrari-test.py is the page; a
/// digit it writes to the window in front ends each of its steps.
#[cfg(feature = "test-telecomanda-intrari")]
fn test_telecomanda_intrari() {
    use drivers::keyboard::Key;
    use net::telecomanda as t;
    use ui::server::{Event, WindowId};
    const A: u64 = 77;
    const B: u64 = 78;
    let hz = arch::x86_64::apic::HZ;
    let wa = ui::create_window(A, "Fereastra A", 300, 200).expect("test: fereastra A");
    let wb = ui::create_window(B, "Fereastra B", 300, 200).expect("test: fereastra B");
    let next = |owner: u64, id: WindowId| match ui::wait_event(owner, id, 90_000) {
        Ok(Some(e)) => e,
        other => panic!("test: niciun eveniment in 90 s: {:?} ({})", other, t::status()),
    };
    let at_b = || ui::window_of(B).expect("test: unde e B");
    // The local mouse moves and no window comes along: nothing stayed held after the page's control.
    let let_go = |what: &str| {
        let deadline = arch::x86_64::apic::ticks() + 60 * hz;
        while t::controlling() || (what == "legatura rupta" && t::watching()) {
            assert!(arch::x86_64::apic::ticks() < deadline, "test: {}: controlul a ramas", what);
            sched::sleep_ms(20);
        }
        sched::sleep_ms(300);
        assert!(!ui::holding(), "test: {}: un buton a ramas apasat", what);
        let before = (at_b(), ui::cursor().unwrap());
        input::push_mouse(input::MouseEvent { dx: 30, dy: 30, buttons: 0 });
        sched::sleep_ms(300);
        assert_eq!(at_b(), before.0, "test: {}: fereastra merge dupa mouse", what);
        assert_eq!(ui::cursor().unwrap(), (before.1.0 + 30, before.1.1 + 30), "test: {}: mouse-ul de aici", what);
        info!("test: telecomanda-intrari: {}: nimic nu a ramas apasat", what);
    };
    assert!(net::wait_ready(5000), "test: DHCP nu a dat nicio adresa");
    t::start(t::PORT_DEFAULT).expect("test: telecomanda nu a pornit");
    let (a, b) = (ui::window_of(A).unwrap(), at_b());
    info!("test: telecomanda-intrari: ferestrele {} {} {} {}", a.0, a.1, b.0, b.1);
    // Many moves and a click at once: the click is on the very pixel asked, on A (raised by it).
    assert_eq!(next(A, wa), Event::Click { x: 5, y: 5, buttons: 1 }, "test: clicul pe A");
    assert_eq!(ui::cursor(), Some((a.0 + 5, a.1 + 5)), "test: locul mouse-ului");
    assert_eq!(ui::top_window().map(|w| w.0), Some(A), "test: A trebuia ridicata");
    info!("test: telecomanda-intrari: clicul a cazut pe pixelul cerut");
    for k in [Key::Char('A'), Key::Char('@'), Key::Char('a'), Key::Left, Key::Enter, Key::Ctrl('c'), Key::Char('z'), Key::Char('z')] {
        assert_eq!(next(A, wa), Event::Key(k), "test: tastele");
    }
    info!("test: telecomanda-intrari: tastele au ajuns ca de la tastatura OS-ului");
    // The wheel turns over B, behind A: B gets it and stays behind. Less than a step at a time is added up.
    assert_eq!(next(B, wb), Event::Wheel { x: 295, y: 195, notches: 2 }, "test: rotita peste B");
    assert_eq!(next(A, wa), Event::Wheel { x: 5, y: 5, notches: -1 }, "test: trei parti de rotita peste A");
    assert_eq!(ui::top_window().map(|w| w.0), Some(A), "test: rotita nu ridica fereastra");
    info!("test: telecomanda-intrari: rotita a ajuns la fereastra de sub mouse");
    // A text, a turn and a click elsewhere right after them: the text and the turn belong to the window they were made in.
    for c in "Bună, ăîșț  1".chars() {
        assert_eq!(next(A, wa), Event::Key(Key::Char(c)), "test: textul in A");
    }
    assert_eq!(next(A, wa), Event::Wheel { x: 5, y: 5, notches: 1 }, "test: rotita dinaintea clicului");
    assert_eq!(next(B, wb), Event::Click { x: 295, y: 195, buttons: 1 }, "test: clicul pe B");
    info!("test: telecomanda-intrari: textul inaintea clicului, fiecare la fereastra lui");
    // Dragged by the title: the window stays where it was left, the moves after that do not take it along.
    assert_eq!(next(B, wb), Event::Key(Key::Char('3')), "test: capatul pasului 3");
    assert_eq!(at_b(), (b.0 + 123, b.1 + 77), "test: fereastra trasa");
    info!("test: telecomanda-intrari: fereastra trasa e unde a fost lasata");
    assert_eq!(next(B, wb), Event::Key(Key::Char('4')), "test: capatul pasului 4");
    assert_eq!(at_b(), (b.0 + 133, b.1 + 77), "test: `sus` ridica butonul");
    info!("test: telecomanda-intrari: `sus` a ridicat butonul");
    // Held while the control stops, then while the link breaks.
    let_go("vedere");
    assert_eq!(at_b(), (b.0 + 143, b.1 + 77), "test: trasa pana la `vedere`");
    let deadline = arch::x86_64::apic::ticks() + 90 * hz;
    while !t::controlling() {
        assert!(arch::x86_64::apic::ticks() < deadline, "test: controlul nu a venit a doua oara ({})", t::status());
        sched::sleep_ms(20);
    }
    let_go("legatura rupta");
    assert_eq!(at_b(), (b.0 + 153, b.1 + 77), "test: trasa pana la ruperea legaturii");
    assert!(t::stop(), "test: serviciul trebuia sa mearga");
    for (o, id) in [(B, wb), (A, wa)] {
        ui::close_window(o, id).expect("test: inchid fereastra");
    }
    info!("test: telecomanda-intrari: gata");
}

/// The remote screen's copied text and files (C-211, T4). tools/telecomanda-schimb-test.py is the page. Here: a file begun
/// before a "power cut", a file whose name looks like a secret, a program that copies something; and, each time the control
/// ends, what is in the folder. The screen changes all the time.
#[cfg(feature = "test-telecomanda-schimb")]
fn test_telecomanda_schimb() {
    use net::telecomanda as t;
    const DIR: &str = "/disk/primite";
    fs::create_dirs(DIR).expect("test: dosarul");
    for name in ["telecomanda.part", "parola-veche.txt"] {
        let p = alloc::format!("{}/{}", DIR, name);
        fs::create(&p, fs::Kind::File).and_then(|()| fs::write(&p, 0, b"ceva")).expect("test: fisierele dinainte");
    }
    assert!(net::wait_ready(5000), "test: DHCP nu a dat nicio adresa");
    t::start(t::PORT_DEFAULT).expect("test: telecomanda nu a pornit");
    let deadline = arch::x86_64::apic::ticks() + 300 * arch::x86_64::apic::HZ;
    let (mut line, mut had_control, mut copied) = (0, false, false);
    while t::watching() || !t::status().contains("sesiuni: 1;") {
        assert!(arch::x86_64::apic::ticks() < deadline, "test: clientul nu a terminat ({})", t::status());
        gfx::console::_print(format_args!("SCHIMB: rand {} pe ecran\n", line));
        line += 1;
        if !copied && ui::clip::get() == "Din pagină: ăîșțâ\n\tal doilea rând".as_bytes() {
            info!("test: telecomanda-schimb: textul paginii e in memoria de copiere");
            sched::sleep_ms(2000);
            ui::clip::set("Din OS: ăîșțâ\nrândul 2".as_bytes()).expect("test: copierea din OS");
            copied = true;
        }
        let has = t::controlling();
        if had_control && !has {
            telecomanda_schimb_list(DIR);
        }
        had_control = has;
        sched::sleep_ms(200);
    }
    assert!(copied, "test: textul paginii nu a ajuns");
    telecomanda_schimb_list(DIR);
    assert!(t::stop(), "test: serviciul trebuia sa mearga");
    info!("test: telecomanda-schimb: gata, {} randuri scrise pe ecran", line);
}

#[cfg(feature = "test-telecomanda-schimb")]
fn telecomanda_schimb_list(dir: &str) {
    sched::sleep_ms(1000); // the session lets go of a file begun at its next step
    let mut names: alloc::vec::Vec<_> = fs::list(dir).expect("test: dosarul").into_iter().map(|(n, _)| n).collect();
    names.sort();
    info!("test: telecomanda-schimb: in dosar: {}", names.join(" | "));
}

/// The remote screen through the relay (P6-491, PLAN-OS 2.3 c). tools/telecomanda-releu-test.py plays the relay (TLS 1.3
/// with the test certificate, reached as 10.0.2.2:18448) and the phone, in order: 409; a link cut; a wrong key; a whole
/// session, with a second viewer on the local port refused; a relay gone silent. The OS must call again by itself after
/// each. Here: no address -> no start; a name that is not the certificate's -> refused, and stopped in the middle of
/// the wait; then the real run, until the links and the phones are counted.
#[cfg(feature = "test-telecomanda-releu")]
fn test_telecomanda_releu() {
    use net::{telecomanda as t, telecomanda_releu as relay};
    relay::self_test();
    assert!(proc::rights::is_secret("/disk/telecomanda.releu"), "test: telecomanda.releu trebuie sa fie fisier secret");
    assert!(net::wait_ready(5000), "test: DHCP nu a dat nicio adresa");
    add_test_root();
    let wait = |what: &str, secs: u64, done: &dyn Fn() -> bool| {
        let deadline = arch::x86_64::apic::ticks() + secs * arch::x86_64::apic::HZ;
        while !done() {
            assert!(arch::x86_64::apic::ticks() < deadline, "test: releu: {} ({})", what, relay::status());
            sched::sleep_ms(50);
        }
    };
    match relay::start() {
        Err(msg) if msg.contains("lipseste adresa") => info!("{}", msg),
        other => panic!("test: releul a pornit fara adresa: {:?}", other),
    }
    assert!(!relay::start_at_boot() && !relay::running(), "test: releul a pornit singur fara adresa");
    let address = |text: &str| {
        let _ = fs::remove("/disk/telecomanda.releu");
        fs::create("/disk/telecomanda.releu", fs::Kind::File).expect("test: telecomanda.releu");
        fs::write("/disk/telecomanda.releu", 0, text.as_bytes()).expect("test: telecomanda.releu");
    };
    address("alt.cyber.local:18448 10.0.2.2\n");
    relay::start().expect("test: releul nu a pornit");
    wait("numele gresit nu a fost refuzat", 30, &|| relay::counters().2.contains("NameMismatch"));
    assert!(relay::counters().0 == 0 && !relay::linked(), "test: legat la un nume gresit");
    assert!(relay::stop(), "test: releul trebuia sa mearga");
    wait("oprirea in mijlocul pauzei", 2, &|| !relay::running());
    info!("test: releu: numele gresit refuzat, oprit in mijlocul pauzei");

    address("# releul de proba\ntest.cyber.local:18448/semn-de-proba-0123456789 10.0.2.2\n");
    t::start(t::PORT_DEFAULT).expect("test: telecomanda nu a pornit");
    // P6-492: from here on as at a boot with the address on the stick: no command.
    assert!(relay::start_at_boot(), "test: adresa trebuia gasita la pornire");
    wait("releul nu a pornit singur", 35, &|| relay::running());
    assert!(relay::start().is_err(), "test: al doilea start trebuia refuzat");
    wait("nicio sesiune prin releu", 90, &|| t::watching());
    info!("test: releu: {}", t::status());
    sched::sleep_ms(1500);
    for i in 0..5 {
        gfx::console::_print(format_args!("RELEU: rand nou pe ecran {} ABCDEFGHIJKLMNOPQRSTUVWXYZ\n", i));
    }
    wait("sesiunea nu s-a incheiat", 60, &|| !t::watching());
    // The links the relay made: cut, wrong key, session, silent, and the one after it.
    wait("legatura nu s-a refacut dupa releul tacut", 60, &|| relay::counters().0 == 5 && relay::linked());
    let (links, phones, error) = relay::counters();
    assert!(phones == 2 && error.contains("fara pong"), "test: releu: {} legaturi, {} telefoane, {}", links, phones, error);
    info!("test: releu: {}", relay::status());
    assert!(t::stop(), "test: serviciile trebuiau sa mearga");
    wait("oprirea", 5, &|| !relay::running() && !t::running());
    info!("test: releu: gata; {}", relay::status());
}

/// The Claude bridge (P6-560, C-202 step b). tools/punte-test.py plays the relay (TLS 1.3 with the test certificate, reached as
/// 10.0.2.2:18449) and claude.ai: both proofs of the key, every tool over the real files of the test disk, what is refused,
/// what closes the link. Here: nothing starts without the key or the address; the desktop shows the bridge; a board command
/// runs while the harness asks for a write; after the failed proofs the bridge stays stopped.
#[cfg(feature = "test-punte")]
fn test_punte() {
    use net::punte as p;
    let put = |path: &str, data: &[u8]| {
        let _ = fs::remove(path);
        fs::create(path, fs::Kind::File).expect("test: punte: fisier");
        fs::write(path, 0, data).expect("test: punte: fisier");
    };
    let wait = |what: &str, secs: u64, done: &dyn Fn() -> bool| {
        let deadline = arch::x86_64::apic::ticks() + secs * arch::x86_64::apic::HZ;
        while !done() {
            assert!(arch::x86_64::apic::ticks() < deadline, "test: punte: {} ({})", what, p::status());
            sched::sleep_ms(50);
        }
    };
    let journal = || alloc::string::String::from_utf8_lossy(&fs::read_all("/disk/raport/punte.txt").unwrap_or_default()).into_owned();
    assert!(net::wait_ready(5000), "test: DHCP nu a dat nicio adresa");
    add_test_root();
    let key = fs::read_all("/disk/cheia-puntii.txt").expect("test: cheia de proba");
    fs::remove("/disk/cheia-puntii.txt").expect("test: cheia de proba");
    assert!(p::start().is_err_and(|e| e.contains("lipseste adresa")), "test: puntea a pornit fara adresa");
    put("/disk/telecomanda.releu", b"# releul de proba\ntest.cyber.local:18449/semn-de-proba-0123456789 10.0.2.2\n");
    assert!(p::start().is_err_and(|e| e.contains("lipseste cheia")), "test: puntea a pornit fara cheie");
    put("/disk/punte.cheie", b"prea-scurta");
    assert!(p::start().is_err_and(|e| e.contains("nu e buna")), "test: puntea a pornit cu o cheie scurta");
    put("/disk/punte.cheie", &key);
    assert!(!p::running() && p::shown() == 0, "test: puntea merge fara sa fie pornita");
    info!("test: punte: nu porneste fara adresa, fara cheie sau cu o cheie scurta");
    // P6-583 (C-206 p. 5): `placa` without a card (QEMU): LIPSESTE, never MASURAT; the four states from made-up copies.
    let card = p::card_text();
    assert!(card.starts_with("placa video: LIPSESTE") && !card.contains("MASURAT") && card.contains("temperatura procesorului: necitita"), "test: punte: placa: {}", card);
    let [missing, idle, idle_old, live, silent] = drivers::gpu_card::self_test_texts();
    assert!(missing.starts_with("placa video: LIPSESTE"), "test: punte: placa lipsa: {}", missing);
    assert!(idle.starts_with("placa video: ODIHNA") && idle.contains("nicio citire de la pornire") && !idle.contains("MASURAT"), "test: punte: odihna: {}", idle);
    assert!(idle_old.starts_with("placa video: ODIHNA") && idle_old.contains("NU e de acum") && !idle_old.contains("MASURAT"), "test: punte: odihna cu citire: {}", idle_old);
    assert!(live.starts_with("placa video: LUCREAZA") && live.contains("MASURAT") && live.contains("64 C"), "test: punte: lucreaza: {}", live);
    assert!(silent.starts_with("placa video: TABLOU MUT") && !silent.contains("MASURAT"), "test: punte: tablou mut: {}", silent);
    info!("test: punte: placa: LIPSESTE fara placa; ODIHNA, LUCREAZA (MASURAT) si TABLOU MUT din copii facute");

    fs::create_dirs("/disk/raport").expect("test: /disk/raport");
    put("/disk/raport/proba.txt", "Raport de prob\u{103}: totul bine.\n".as_bytes());
    put("/disk/raport/github.token", b"SECRET-DE-PROBA");
    put("/disk/in-afara.txt", b"SECRET-DE-PROBA");
    // P6-561: a full journal is put aside, and the one put aside before it goes.
    put("/disk/raport/punte-vechi.txt", b"cel mai vechi");
    put("/disk/raport/punte.txt", &alloc::vec![b'.'; 256 * 1024 + 1]);
    let desktop = proc::spawn_path("/bin/desktop", &["desktop"]).expect("test: desktop");
    p::start().expect("test: puntea nu a pornit");
    assert!(p::start().is_err(), "test: al doilea start trebuia refuzat");
    assert!(fs::size("/disk/raport/punte-vechi.txt") == Ok(256 * 1024 + 1) && journal().len() < 1000, "test: punte: jurnalul plin nu s-a mutat");
    wait("nicio legatura", 60, &|| p::counters().0 == 1);
    assert!(p::counters().2 == 0, "test: punte: cheile gresite nu s-au sters dupa una buna");
    // P6-580 (C-206 p. 3): Adrian's key for a list, put once the harness was refused without it; the list runs and ends (`ramai`).
    wait("lista-porneste fara cheie", 150, &|| journal().contains("lista-porneste \u{b7} sha256 ") && journal().contains("lipseste cheia lui Adrian /usb/hub/permite-punte-lista"));
    fs::create_dirs("/usb/hub").expect("test: punte: /usb/hub");
    put("/usb/hub/permite-punte-lista", b"da\n");
    wait("lista pornita prin punte", 60, &|| journal().contains("lista pornita prin punte: gata, OS-ul ramane pornit"));
    info!("test: punte: lista pornita prin punte a rulat");
    // P6-584 (C-206 p. 4): `actualizeaza` refused without the restart key, then started with it; in QEMU the stick is not
    // writable, so the cycle stops at once (nothing changed) and its end is in the bridge's journal, the cycle's state gone.
    wait("actualizeaza fara cheia de repornire", 90, &|| journal().contains("actualizeaza \u{b7} os-999 \u{b7} REFUZAT: refuzat: lipseste ") && journal().contains("coada-reporneste"));
    let restart_key = "/usb/hub/coada-reporneste"; // `hubcmd::dir()` outside the ghpush build
    put(restart_key, b"");
    wait("actualizarea prin punte", 90, &|| journal().contains("actualizeaza os-999: CICLU OPRIT la actualizare"));
    assert!(journal().contains("actualizeaza \u{b7} os-999 \u{b7} gata, actualizarea a inceput") && journal().contains("actualizeaza os-999: incepe (cerut prin punte)"), "test: punte: actualizeaza: {}", journal());
    assert!(!shell::ciclu::in_progress(), "test: punte: actualizeaza: ciclul a ramas pe stick");
    let _ = fs::remove(restart_key);
    info!("test: punte: actualizeaza (C-206 p. 4): candidat refuzat, fara cheia de repornire refuzat, cu ea pornit si oprit curat OK");
    // The harness has written /disk/punte/gata.txt: from here a board command runs, until a write was refused because of it.
    wait("cererile nu au ajuns", 90, &|| fs::kind("/disk/punte/gata.txt").is_ok());
    sched::sleep_ms(1500);
    info!("PUNTE: captura");
    sched::sleep_ms(1500);
    {
        let _board = net::telecomanda::board_busy();
        wait("scrierea cu placa ocupata nu a fost refuzata", 60, &|| {
            // P6-580: the harness's last call while the card works; the board is given back only after it.
            let j = journal();
            j.contains("scrie \u{b7} /disk/punte/ocupat.txt \u{b7} REFUZAT: placa lucreaza") && j.contains("opreste-calculatorul \u{b7} - \u{b7} REFUZAT: placa lucreaza")
        });
    }
    info!("test: punte: cat lucreaza placa, scrierea e refuzata");
    wait("puntea nu s-a oprit dupa cheile gresite", 120, &|| !p::running());
    let (links, requests, wrong, error) = p::counters();
    assert!(links == 2 && wrong == 3 && error.contains("3 chei gresite"), "test: punte: {} legaturi, {} chei gresite, {}", links, wrong, error);
    assert!(!p::stop() && p::shown() == 0, "test: puntea merge dupa oprire");
    let text = journal();
    assert!(!text.contains("SECRET") && !text.contains("Raport de") && !text.contains("cyber.local"), "test: punte: jurnalul arata prea mult: {}", text);
    for want in ["pornita de la consola", "scrie \u{b7} /disk/punte/gata.txt \u{b7} gata", "citeste \u{b7} /disk/raport/github.token \u{b7} REFUZAT: nu exista", "copiaza \u{b7} ", "prea multe cereri", "3 chei gresite la rand", "oprita", "legatura 1: legata dupa ", "legatura 2: legata dupa ", "legatura a cazut (cerere prea mare) dupa "] {
        assert!(text.contains(want), "test: punte: lipseste din jurnal `{}`: {}", want, text);
    }
    assert!(fs::list("/disk/punte").unwrap().iter().all(|(n, _)| !n.ends_with(".punte-nou")), "test: punte: a ramas un fisier neterminat");
    // Stopped at the console, in the middle of the calls.
    p::start().expect("test: puntea nu a pornit din nou");
    assert!(p::running() && p::stop(), "test: puntea trebuia sa mearga");
    wait("oprirea", 30, &|| !p::running());
    // P6-577 (C-206 p. 1): as at a boot with the key and the address on the disk: no command. Without the key: nothing.
    assert!(crate::servicii::enabled("punte"), "test: punte: pornirea la boot trebuia sa fie pornita implicit");
    let key_now = fs::read_all("/disk/punte.cheie").expect("test: punte: cheia");
    fs::remove("/disk/punte.cheie").expect("test: punte: cheia");
    assert!(!p::start_at_boot(), "test: punte: a cerut pornirea fara cheie");
    sched::sleep_ms(500);
    assert!(!p::running(), "test: punte: a pornit singura fara cheie");
    put("/disk/punte.cheie", &key_now);
    assert!(p::start_at_boot(), "test: punte: cheia si adresa trebuiau gasite la pornire");
    wait("nu a pornit singura", 40, &|| p::running());
    assert!(journal().contains("pornita singura la pornire (cheia din /disk/punte.cheie)"), "test: punte: lipseste din jurnal pornirea singura");
    info!("test: punte: pornita singura la pornire, fara comanda");
    assert!(p::stop(), "test: punte: trebuia sa mearga");
    wait("oprirea", 30, &|| !p::running());
    let _ = proc::kill(desktop);
    info!("test: punte: gata; {} cereri; {}", requests, p::status());
}

/// The bridge held open for the lab's relay (C-202, P6-562): the joint probe on TUF. The address (`telecomanda.releu`), the key
/// (`punte.cheie`) and how long (`punte-secunde.txt`, 180 s when missing) are on the test disk, put there by
/// tools/before-punte-tine.sh; the relay and claude.ai's side are the lab's (or, in CI, tools/punte-test.py --tine). The kernel
/// only starts the bridge, says how it is every 30 s, and stops it at the end. It fails if no link was made or the bridge
/// stopped by itself. Neither the address nor the key is printed.
#[cfg(feature = "test-punte-tine")]
fn test_punte_tine() {
    use net::punte as p;
    let hz = arch::x86_64::apic::HZ;
    let now = arch::x86_64::apic::ticks;
    assert!(net::wait_ready(5000), "test: DHCP nu a dat nicio adresa");
    add_test_root();
    let secs = fs::read_all("/disk/punte-secunde.txt")
        .ok()
        .and_then(|b| core::str::from_utf8(&b).ok().and_then(|t| t.trim().parse::<u64>().ok()))
        .unwrap_or(180)
        .clamp(10, 3600);
    p::start().unwrap_or_else(|why| panic!("test: punte-tine: puntea nu a pornit: {}", why));
    info!("test: punte-tine: pornita, o tin {} s", secs);
    let begin = now();
    let mut said = 0;
    while now() < begin + secs * hz {
        assert!(p::running(), "test: punte-tine: puntea s-a oprit singura dupa {} s ({})", (now() - begin) / hz, p::status());
        let at = (now() - begin) / hz;
        if at >= said + 30 {
            said = at;
            info!("test: punte-tine: la {} s: {}", at, p::status());
        }
        sched::sleep_ms(250);
    }
    let (links, requests, _, error) = p::counters();
    info!("test: punte-tine: la capat: {}", p::status());
    assert!(p::stop(), "test: punte-tine: puntea nu mai mergea la capat");
    let deadline = now() + 60 * hz;
    while p::running() {
        assert!(now() < deadline, "test: punte-tine: puntea nu s-a oprit in 60 s");
        sched::sleep_ms(100);
    }
    assert!(links >= 1, "test: punte-tine: nicio legatura in {} s (ultima eroare: {})", secs, error);
    info!("test: punte-tine: gata; {} legaturi, {} cereri in {} s", links, requests, secs);
}

/// P6-578 (C-206 p. 2): a restart or a switch-off asked through the bridge. tools/punte-test.py --fapta plays the relay and
/// claude.ai: the refusals first, then one good request; the machine must then restart or switch off by itself (QEMU ends:
/// `reset`). Here: the bridge only starts and waits.
#[cfg(feature = "test-punte-putere")]
fn test_punte_putere() {
    use net::punte as p;
    assert!(net::wait_ready(5000), "test: DHCP nu a dat nicio adresa");
    add_test_root();
    assert!(acpi::fadt::sleep_s5().is_some(), "test: punte-putere: QEMU are _S5_, dar nu a fost citit");
    p::start().unwrap_or_else(|why| panic!("test: punte-putere: puntea nu a pornit: {}", why));
    info!("test: punte-putere: pornita, astept cererea");
    sched::sleep_ms(150_000);
    panic!("test: punte-putere: calculatorul nu s-a repornit / oprit ({})", p::status());
}

/// Programs on the network (P5-05): /bin/fetch downloads the test page over TCP, /bin/udp talks to the UDP
/// echo server (both started by tools/before-appnet.sh); their output goes to the serial port.
#[cfg(feature = "test-appnet")]
fn test_appnet() {
    assert!(net::wait_ready(5000), "test: DHCP nu a dat nicio adresa");
    for (args, what) in [
        (&["fetch", "10.0.2.2", "18080", "/mic.txt"][..], "fetch"),
        (&["fetch", "10.0.2.2", "18080", "/lipsa.txt"][..], "fetch (pagina lipsa)"),
        (&["udp", "10.0.2.2", "15354", "salut"][..], "udp"),
    ] {
        let id = proc::spawn_path(alloc::format!("/bin/{}", args[0]).as_str(), args).expect("test: program de retea");
        let code = proc::wait_child(id);
        info!("test: {} a iesit cu codul {}", what, code);
    }
    // The Network app: clear the address box, type the gateway, Enter = four pings; then Esc.
    use drivers::keyboard::{Key, push_key};
    let app = proc::spawn_path("/bin/network", &["network"]).expect("test: network");
    let deadline = arch::x86_64::apic::ticks() + 10 * arch::x86_64::apic::HZ;
    while !ui::top_window().is_some_and(|(o, _)| o == app) {
        assert!(arch::x86_64::apic::ticks() < deadline, "test: aplicatia Retea nu porneste");
        sched::sleep_ms(10);
    }
    sched::sleep_ms(300);
    for _ in 0..10 {
        push_key(Key::Backspace);
    }
    for c in "10.0.2.2".chars() {
        push_key(Key::Char(c));
    }
    push_key(Key::Enter);
    sched::sleep_ms(1500); // four pings, 200 ms apart at most in QEMU
    info!("NETWORK: captura");
    sched::sleep_ms(1000);
    push_key(Key::Escape);
    assert!(proc::wait(app) == 0, "test: aplicatia Retea nu s-a inchis");
    info!("test: aplicatia Retea OK");
}

/// HTTPS from a program (P5-16): /bin/fetch talks TLS 1.3 to the OpenSSL test server (tools/before-https.sh, reached
/// as 10.0.2.2:18443). The test root is put in /etc/certs only here: its private key is public (tls/tests/data).
#[cfg(feature = "test-https")]
fn test_https() {
    assert!(net::wait_ready(5000), "test: DHCP nu a dat nicio adresa");
    // The real roots (Mozilla list, tools/roots.py) come with the image.
    let real = fs::list("/etc/certs").map(|l| l.len()).unwrap_or(0);
    info!("test: {} radacini de incredere in /etc/certs", if real > 100 { "peste 100" } else { "prea putine" });
    add_test_root();
    let mut r = [0u8; 16];
    random::fill(&mut r);
    let mut r2 = [0u8; 16];
    random::fill(&mut r2);
    assert!(r != r2 && r != [0; 16], "test: numerele aleatoare se repeta");
    info!("test: aleator {} (RDRAND: {})", if r != r2 { "diferit la fiecare cerere" } else { "?" }, random::hardware());
    let url = "https://test.cyber.local:18443/pagina";
    for (args, what) in [
        (&["fetch", url, "10.0.2.2"][..], "fetch https"),
        (&["fetch", "https://alt.cyber.local:18443/", "10.0.2.2"][..], "fetch https (nume gresit)"),
    ] {
        let start = arch::x86_64::apic::ticks();
        let id = proc::spawn_path("/bin/fetch", args).expect("test: /bin/fetch");
        let code = proc::wait_child(id);
        let ms = (arch::x86_64::apic::ticks() - start) * 1000 / arch::x86_64::apic::HZ;
        info!("test: {} a iesit cu codul {} in {} ms", what, code, ms);
    }
}

/// The text browser (P6-53): /bin/web against the small site of tools/web-test-server.py (HTTPS on 10.0.2.2:18447,
/// plain HTTP on 10.0.2.2:18448): the start page, link 1 of it, a saved screen page, a redirect, plain text,
/// a missing page and a link number that does not exist.
#[cfg(feature = "test-web")]
fn test_web() {
    assert!(net::wait_ready(5000), "test: DHCP nu a dat nicio adresa");
    add_test_root();
    let a = "10.0.2.2";
    for (args, what) in [
        (&["web", "https://test.cyber.local:18447/", "--adresa", a][..], "web pagina de start"),
        (&["web", "1", "--adresa", a, "--linii", "20"][..], "web legatura 1"),
        (&["web", "--pagina", "3", "--linii", "20"][..], "web pagina 3"),
        (&["web", "1", "--adresa", a, "--linii", "8"][..], "web legatura 1 (inapoi)"),
        (&["web", "http://test.cyber.local:18448/vechi", "--adresa", a, "--linii", "5"][..], "web http + redirectionare"),
        (&["web", "https://test.cyber.local:18447/text.txt", "--adresa", a][..], "web text simplu"),
        (&["web", "https://test.cyber.local:18447/lipsa", "--adresa", a][..], "web pagina lipsa"),
        (&["web", "9"][..], "web legatura inexistenta"),
        // P6-61 step 6 (F6b): forms, GET and POST, values given and the starting ones (hidden, checked, selected).
        (&["web", "https://test.cyber.local:18447/formular", "--adresa", a][..], "web pagina cu formulare"),
        (&["web", "--formular", "1", "nu-exista=1"][..], "web formular camp lipsa"),
        (&["web", "--formular", "1", "q=mere si pere", "--adresa", a][..], "web formular GET"),
        (&["web", "https://test.cyber.local:18447/formular", "--adresa", a][..], "web pagina cu formulare (iar)"),
        (&["web", "--formular", "2", "mesaj=Salut, ăîș!", "--adresa", a][..], "web formular POST"),
        // F6b: basic CSS hides what the page hides (checked below in /tmp/web/pagina.txt); hidden fields still go.
        (&["web", "https://test.cyber.local:18447/stil", "--adresa", a][..], "web pagina cu stil"),
        (&["web", "--formular", "1", "--adresa", a][..], "web formular cu camp ascuns"),
        // F6b: the images of a page; image 1 (PNG made by the test server) decoded and shown in a window, closed with Esc.
        (&["web", "https://test.cyber.local:18447/", "--adresa", a, "--linii", "3"][..], "web pagina cu imagine"),
        (&["web", "--imagini"][..], "web lista de imagini"),
        (&["web", "--imagine", "1", "--adresa", a][..], "web imagine"),
        (&["web", "--imagine", "2", "--adresa", a][..], "web imagine inexistenta"),
    ] {
        let id = proc::spawn_path("/bin/web", args).expect("test: /bin/web");
        if what == "web imagine" {
            let deadline = arch::x86_64::apic::ticks() + 15 * arch::x86_64::apic::HZ;
            while !ui::top_window().is_some_and(|(o, _)| o == id) {
                assert!(arch::x86_64::apic::ticks() < deadline, "test web: fereastra imaginii nu apare");
                sched::sleep_ms(20);
            }
            sched::sleep_ms(300);
            serial_println!("WEB: captura imagine");
            sched::sleep_ms(1500); // the harness saves the screen now
            drivers::keyboard::push_key(drivers::keyboard::Key::Escape);
        }
        let code = proc::wait_child(id);
        info!("test: {} a iesit cu codul {}", what, code);
        if what == "web pagina cu stil" {
            let page = fs::read_all("/tmp/web/pagina.txt").expect("test: /tmp/web/pagina.txt");
            let page = core::str::from_utf8(&page).unwrap_or("");
            for word in ["RECLAMA", "LEGATURA", "SECRET", "ATRIBUT", "INLINE", "ASCUNS", "CAMP"] {
                assert!(!page.contains(word), "test web: CSS: {} se vede", word);
            }
            info!("test: web CSS de baza: nimic din ce ascunde pagina nu se vede");
        }
    }
}

/// Adds the test root (tls/tests/data, its private key is public) to /etc/certs, under the name the programs look
/// for (its subject id). Only test builds do this.
#[cfg(any(feature = "test-https", feature = "test-https-nucleu", feature = "test-telecomanda-releu", feature = "test-punte", feature = "test-punte-tine", feature = "test-punte-putere", feature = "test-web", feature = "test-navigator", feature = "test-navigator-stil", feature = "test-navigator-n1", feature = "test-navigator-n2", feature = "test-claude", feature = "test-claude-app", feature = "test-claude-tools", feature = "test-update", feature = "test-magazin", feature = "test-ghpush", feature = "test-urgenta", feature = "test-agent", feature = "test-auto-agent", feature = "test-auto-punte", feature = "test-git-retea", feature = "test-claude-git", feature = "test-email", feature = "test-email-fereastra", feature = "test-email-dosare", feature = "test-email-noi", feature = "test-email-mutare", feature = "test-email-necitite", feature = "test-email-redirectionare", feature = "test-email-conturi", feature = "test-email-agenda", feature = "test-email-ciorne", feature = "test-email-semnatura", feature = "test-email-ciorne-cont", feature = "test-email-stea", feature = "test-email-filtru", feature = "test-email-alese", feature = "test-email-alese-refuz", feature = "test-email-fisiere", feature = "test-email-fisiere-capcane", feature = "test-email-deschide", feature = "test-email-deschide-capcane", feature = "test-email-clic-capcane", feature = "test-email-agrafa", feature = "test-email-proba"))]
fn add_test_root() {
    let root: &[u8] = include_bytes!("../../tls/tests/data/root.der");
    let subject = cyber_crypto::x509::Cert::parse(root).expect("test: radacina de test").subject;
    let id = cyber_crypto::x509::subject_id(subject);
    let path = alloc::format!("/etc/certs/{}.0", core::str::from_utf8(&id).unwrap());
    let _ = fs::create(&path, fs::Kind::File);
    fs::write(&path, 0, root).expect("test: radacina de test");
}

/// The Claude API client (P6-04): /bin/claude talks to the imitation of the API (tools/claude-test-server.py, reached
/// as 10.0.2.2:18444), which checks the request; then a wrong key and a missing key. No real key is ever used here.
#[cfg(feature = "test-claude")]
fn test_claude() {
    assert!(net::wait_ready(5000), "test: DHCP nu a dat nicio adresa");
    add_test_root();
    let conf = b"# test: the imitation of the API\nhost = test.cyber.local\nport = 18444\naddress = 10.0.2.2\nkey = /etc/claude.key\n";
    let _ = fs::create("/etc/claude.conf", fs::Kind::File);
    fs::write("/etc/claude.conf", 0, conf).expect("test: /etc/claude.conf");
    let run = |key: Option<&[u8]>, what: &str| {
        let _ = fs::remove("/etc/claude.key");
        if let Some(k) = key {
            fs::create("/etc/claude.key", fs::Kind::File).expect("test: cheia");
            fs::write("/etc/claude.key", 0, k).expect("test: cheia");
        }
        let start = arch::x86_64::apic::ticks();
        let id = proc::spawn_path("/bin/claude", &["claude", "Ce", "faci,", "Claude?"]).expect("test: /bin/claude");
        let code = proc::wait_child(id);
        let ms = (arch::x86_64::apic::ticks() - start) * 1000 / arch::x86_64::apic::HZ;
        info!("test: claude ({}) a iesit cu codul {} in {} ms", what, code, ms);
    };
    run(Some(b"sk-test-cyber\n"), "cheie buna");
    run(Some(b"sk-gresita"), "cheie gresita");
    run(None, "fara cheie");
}

/// The on-board agent (P6-202, C-166 step 1): /bin/agent against the imitation of the API (as `test_claude`):
/// ping with the good key (the cost goes into the ledger), `cheltuieli`, a question, the daily cap reached (refused
/// before any request, the ledger says why), no key. Settings and key in /etc, the agent's folder /etc/agent.
#[cfg(feature = "test-agent")]
fn test_agent() {
    assert!(net::wait_ready(5000), "test: DHCP nu a dat nicio adresa");
    add_test_root();
    let put = |path: &str, data: &[u8]| {
        let _ = fs::remove(path);
        fs::create(path, fs::Kind::File).expect("test: fisier");
        fs::write(path, 0, data).expect("test: fisier");
    };
    let settings = |cap: &str| {
        alloc::format!(
            "# test: the imitation of the API\nhost = test.cyber.local\nport = 18444\naddress = 10.0.2.2\nplafon_zi = {}\npret_intrare = 5\npret_iesire = 25\n",
            cap
        )
    };
    put("/etc/agent.setari", settings("40").as_bytes());
    put("/etc/claude.cheie", b"sk-test-cyber\n");
    let run = |args: &[&str], what: &str| -> i64 {
        let id = proc::spawn_path("/bin/agent", args).expect("test: /bin/agent");
        let code = proc::wait_child(id);
        info!("test: agent ({}) a iesit cu codul {}", what, code);
        code
    };
    assert_eq!(run(&["agent", "ping"], "ping"), 0, "test: agent ping");
    assert_eq!(run(&["agent", "\"Ce", "faci?\""], "intrebare"), 0, "test: agent intrebare");
    assert_eq!(run(&["agent", "cheltuieli"], "cheltuieli"), 0, "test: agent cheltuieli");
    let ledger = fs::read_all("/etc/agent/cheltuieli.txt").expect("test: registrul cheltuielii lipseste");
    let ledger = core::str::from_utf8(&ledger).expect("test: registrul nu e text");
    info!("test: agent: registrul are {} randuri", ledger.lines().count());
    // P6-209: the cache read (100 tokens) priced at 1/10 of the input: 20 x 5 + 100 x 0.5 + 3 x 25 = 225 micro-dollars.
    assert!(ledger.contains(" ping intrare=20 cache=100 iesire=3 cost_u=225 "), "test: randul ping: {}", ledger);
    assert!(!ledger.contains("sk-test"), "test: cheia a ajuns in registru");
    // The cap: 0.000500 $ is below what the two requests cost (225 + 350 micro-dollars): refused, no request sent.
    put("/etc/agent.setari", settings("0.0005").as_bytes());
    assert_eq!(run(&["agent", "ping"], "plafon"), 1, "test: plafonul nu a oprit agentul");
    let ledger = fs::read_all("/etc/agent/cheltuieli.txt").expect("test: registrul");
    assert!(core::str::from_utf8(&ledger).unwrap_or("").contains(" PLAFON plafonul zilei atins"), "test: plafonul nu e in registru");
    put("/etc/agent.setari", settings("40").as_bytes());
    // P6-203: the read-only tools, scripted by the imitation of the API (each step checks the previous result).
    assert_eq!(run(&["agent", "Fa", "testul", "agentului"], "unelte"), 0, "test: uneltele agentului");
    // P6-219 (C-166 step 4): the repairs the imitation asked for: max_tokens written, the cap untouched, all four noted.
    let setari = fs::read_all("/etc/agent.setari").expect("test: agent.setari");
    let setari = core::str::from_utf8(&setari).expect("test: agent.setari nu e text");
    assert!(setari.contains("max_tokens = 4096") && setari.contains("plafon_zi = 40\n") && !setari.contains("1000"), "test: agent.setari dupa repara: {}", setari);
    let repairs = fs::read_all("/etc/agent/reparatii.txt").expect("test: /etc/agent/reparatii.txt lipseste");
    let repairs = core::str::from_utf8(&repairs).expect("test: reparatii.txt nu e text");
    info!("test: agent: reparatii: {} facute, {} refuzate", repairs.matches("-> FACUT").count(), repairs.matches("-> REFUZAT").count());
    let sessions = fs::list("/etc/agent/sesiuni").expect("test: dosarul sesiunilor lipseste");
    info!("test: agent: {} sesiuni pastrate", sessions.len());
    // P6-204 (C-166 step 3): `agent veghe 0 2` = two tours at once against the imitations of the API and of GitHub
    // (tools/ghpush-test-server.py, the hub = its test repository): the first sees the WARN line below (an alert),
    // the second nothing new; live/os-agent.md made, then rewritten; the day's log in rezultate/os-automat/.
    put("/etc/github.conf", b"host = test.cyber.local\nport = 18447\naddress = 10.0.2.2\ntoken = /etc/github.token\nhub = Adriancu91/note-test\ncod = Adriancu91/note-test\n");
    put("/etc/github.token", b"tok-gh\n");
    // P6-220 (C-166 step 5): the code tools against the GitHub imitation: read a file and a folder, three proposals
    // refused (a CI workflow, a bad subject, the same branch again), one made on agent/<day>-proba.
    assert_eq!(run(&["agent", "Fa", "testul", "propunerii"], "propuneri"), 0, "test: propunerile agentului");
    let props = fs::read_all("/etc/agent/propuneri.txt").expect("test: /etc/agent/propuneri.txt lipseste");
    let props = core::str::from_utf8(&props).expect("test: propuneri.txt nu e text");
    info!("test: agent: propuneri: {} facute, {} refuzate", props.matches("-> FACUT").count(), props.matches("-> REFUZAT").count());
    assert!(!props.contains("tok-gh"), "test: tokenul in propuneri.txt");
    // P6-222 (C-166 step 6, part 1): the command channel in the GitHub imitation (live/os-agent-comenzi.md): the format
    // check offline, then one pass: `mem` and a white-listed repair done, `test-placa` and `rm` refused by the OS.
    // P6-223 (part 2): the kernel's gate for signed board commands (pure checks), then the live key and the board key
    // on the test stick (/etc/hub): pass 1 = `mem` and the repair done; unsigned `test-placa`, `rm` and the wrong
    // signature refused (5 of the 6 new); pass 2 = the good signature passes the kernel's gate (journal `7 incepe`),
    // then board_test refuses it (no permite-test-placa in QEMU): nothing is written to any board.
    shell::agentplaca::self_test();
    let _ = fs::create("/etc/hub", fs::Kind::Dir);
    put("/etc/hub/live.cheie", b"cheie-de-proba-a-canalului-viu-P6-109-qemu");
    put("/etc/hub/permite-live-placa", b"da\n");
    assert_eq!(run(&["agent", "comenzi", "--proba"], "comenzi proba"), 0, "test: agent comenzi --proba");
    assert_eq!(run(&["agent", "comenzi"], "comenzi"), 0, "test: agent comenzi");
    assert_eq!(run(&["agent", "comenzi"], "comenzi a doua trecere"), 0, "test: agent comenzi (a doua trecere)");
    let cmds = fs::read_all("/etc/agent/comenzi.txt").expect("test: /etc/agent/comenzi.txt lipseste");
    let cmds = core::str::from_utf8(&cmds).expect("test: comenzi.txt nu e text");
    info!("test: agent: comenzi: {} gata, {} refuzate", cmds.matches("-> GATA").count(), cmds.matches("-> REFUZAT").count());
    assert!(cmds.matches("-> GATA").count() == 2 && cmds.matches("-> REFUZAT").count() == 4, "test: comenzi.txt: {}", cmds);
    assert!(cmds.contains("REFUZAT: semnatura gresita") && cmds.contains("fara semnatura centrului"), "test: comenzi.txt (semnaturi): {}", cmds);
    assert!(!cmds.contains("tok-gh") && !cmds.contains("cheie-de-proba"), "test: tokenul sau cheia in comenzi.txt");
    let signed = fs::read_all("/etc/hub/agent-placa.txt").expect("test: /etc/hub/agent-placa.txt lipseste");
    let signed = core::str::from_utf8(&signed).expect("test: agent-placa.txt nu e text");
    assert!(signed.starts_with("7 incepe ") && signed.contains("\n7 refuz ") && !signed.contains("6 incepe"), "test: agent-placa.txt: {}", signed);
    info!("test: agent: comanda semnata 7 a trecut poarta nucleului, board_test a refuzat-o (fara cheile lui Adrian)");
    let _ = fs::remove("/etc/hub/permite-live-placa");
    // P6-267: a MAC address and a serial in the log must not reach the live page or the day file.
    warn!("test: net de proba pentru agent: placa pornita, MAC 52:54:00:ab:cd:ef, adresa 192.168.1.37, disc serial WD-123456789");
    warn!("test: abatere de proba pentru agent veghe (P6-204)");
    // P6-209: `0 2 0` = Claude's summary on every tour (2 requests); then `0 2` = the settings' 10 minutes: the first
    // tour with the summary, the second only the raw numbers (1 request more).
    assert_eq!(run(&["agent", "veghe", "0", "2", "0"], "veghe"), 0, "test: agent veghe");
    let live = fs::read_all("/etc/agent/live/os-agent.md").expect("test: /etc/agent/live/os-agent.md lipseste");
    let live = core::str::from_utf8(&live).expect("test: os-agent.md nu e text");
    assert!(live.contains("tura 2 · fara abateri noi"), "test: os-agent.md: {}", live);
    // P6-561 (C-202): the Claude bridge's journal is on the page once there is one: its last 10 lines, and nothing that closes the block.
    assert!(!live.contains("Puntea Claude"), "test: os-agent.md: puntea, desi nu are jurnal");
    let lines: alloc::string::String = (1..=12).map(|i| alloc::format!("2026-12-20 11:{:02}:00 \u{b7} scrie \u{b7} /disk/punte/nota{}```.txt \u{b7} gata, 5 octeti\n", i, i)).collect();
    fs::create_dirs("/disk/raport").expect("test: /disk/raport");
    put("/disk/raport/punte.txt", lines.as_bytes());
    assert_eq!(run(&["agent", "veghe", "0", "2"], "veghe cifre"), 0, "test: agent veghe (doar cifre)");
    let live = fs::read_all("/etc/agent/live/os-agent.md").expect("test: os-agent.md");
    let live = core::str::from_utf8(&live).expect("test: os-agent.md nu e text");
    assert!(live.contains("## Cifrele brute (la fiecare 0 min, fara Claude)") && live.contains("urmatorul la abatere"), "test: os-agent.md (cifre): {}", live);
    let bridge = live.split("## Puntea Claude").nth(1).unwrap_or("");
    assert!(bridge.contains("nota3'''.txt") && bridge.contains("nota12'''.txt") && !bridge.contains("nota2'''") && bridge.matches("```").count() == 2, "test: os-agent.md (puntea): {}", live);
    info!("test: agent veghe: ultimele 10 randuri ale puntii Claude in pagina vie (P6-561)");
    let days = fs::list("/etc/agent/live").expect("test: dosarul live");
    // P6-267: the test line is there, hidden (the day file keeps tour 1's deviations).
    let hidden = days.iter().any(|(name, _)| {
        let t = fs::read_all(&alloc::format!("/etc/agent/live/{}", name)).unwrap_or_default();
        let t = core::str::from_utf8(&t).unwrap_or("");
        t.contains("MAC xx:xx:xx:xx:xx:xx, adresa x.x.x.x, disc serial (ascuns)")
    });
    assert!(hidden, "test: agent veghe: randul de proba cu MAC / IP / serial nu apare ascuns");
    info!("test: agent veghe: adresa MAC, adresa IP si serialul ascunse (P6-267, P6-389)");
    info!("test: agent veghe: {} fisiere in /etc/agent/live", days.len());
    for (name, _) in days.iter() {
        let text = fs::read_all(&alloc::format!("/etc/agent/live/{}", name)).unwrap_or_default();
        assert!(!text.windows(6).any(|w| w == b"tok-gh" || w == b"sk-tes"), "test: un secret in {}", name);
        // P6-267: no MAC address (the test one, nor QEMU's 52:54:00:…) and no serial.
        assert!(!text.windows(8).any(|w| w == b"52:54:00") && !text.windows(9).any(|w| w == b"123456789"), "test: o adresa MAC sau un serial in {}", name);
        // P6-389: no IP address (the test one, nor QEMU's 10.0.2.x from DHCP).
        assert!(!text.windows(12).any(|w| w == b"192.168.1.37") && !text.windows(9).any(|w| w == b"10.0.2.15"), "test: o adresa IP in {}", name);
    }
    let ledger = fs::read_all("/etc/agent/cheltuieli.txt").expect("test: registrul");
    info!("test: agent veghe: {} cereri veghe in registru", core::str::from_utf8(&ledger).unwrap_or("").matches(" veghe intrare=").count());
    let _ = fs::remove("/etc/claude.cheie");
    assert_eq!(run(&["agent", "ping"], "fara cheie"), 1, "test: agent fara cheie");
    info!("test: agentul de bord OK (ping, intrebare, cheltuieli, plafon, unelte de citire, fara cheie)");
}

/// P6-206 (C-166 step 3): before the list of scenario `auto-agent` runs: the network, the test root, and GitHub pointed
/// at its imitation (tools/ghpush-test-server.py). The key, the token and agent.setari (the API imitation) are on the
/// test disk (tests/disk/auto-agent/), as they would be on the stick.
/// P6-770 (C-221 (C)): the bridge is started by the boot's own function before the list (`tests/disk/auto-punte`); the harness
/// relay (`punte-test.py --lista`) asks `stare` while the list runs and wants `scrie` refused; at the list's end the OS restarts.
#[cfg(feature = "test-auto-punte")]
fn test_auto_punte_setup() {
    assert!(net::wait_ready(5000), "test: DHCP nu a dat nicio adresa");
    add_test_root();
    assert!(fs::kind("/disk/auto/teste.txt").is_ok(), "test: auto-punte: lista lipseste de pe disc");
    assert!(start_bridge_at_boot(), "test: auto-punte: cheia si adresa trebuiau gasite inaintea listei");
    info!("test: auto-punte: puntea ceruta inaintea listei");
}

#[cfg(feature = "test-auto-agent")]
fn test_auto_agent_setup() {
    assert!(net::wait_ready(5000), "test: DHCP nu a dat nicio adresa");
    add_test_root();
    let conf = b"host = test.cyber.local\nport = 18447\naddress = 10.0.2.2\ntoken = /disk/github.token\nhub = Adriancu91/note-test\n";
    let _ = fs::create("/etc/github.conf", fs::Kind::File);
    fs::write("/etc/github.conf", 0, conf).expect("test: /etc/github.conf");
    info!("test: auto-agent: retea, radacina de test, GitHub = imitatia");
}

/// The Claude chat window (P6-05): typed messages go to the imitation of the API (as in `test_claude`), the answers
/// appear in the window (screenshot), the whole conversation is sent each time, Esc closes it.
#[cfg(feature = "test-claude-app")]
fn test_claude_app() {
    use drivers::keyboard::{Key, push_key};
    assert!(net::wait_ready(5000), "test: DHCP nu a dat nicio adresa");
    add_test_root();
    let conf = b"host = test.cyber.local\nport = 18444\naddress = 10.0.2.2\nkey = /etc/claude.key\n";
    let _ = fs::create("/etc/claude.conf", fs::Kind::File);
    fs::write("/etc/claude.conf", 0, conf).expect("test: /etc/claude.conf");
    let _ = fs::create("/etc/claude.key", fs::Kind::File);
    fs::write("/etc/claude.key", 0, b"sk-test-cyber\n").expect("test: cheia");
    let app = proc::spawn_path("/bin/claude-app", &["claude-app"]).expect("test: /bin/claude-app");
    let deadline = arch::x86_64::apic::ticks() + 10 * arch::x86_64::apic::HZ;
    while !ui::top_window().is_some_and(|(o, _)| o == app) {
        assert!(arch::x86_64::apic::ticks() < deadline, "test: fereastra Claude nu se deschide");
        sched::sleep_ms(10);
    }
    let typed = |text: &str| {
        for ch in text.chars() {
            push_key(Key::Char(ch));
            sched::sleep_ms(20);
        }
        push_key(Key::Enter);
        sched::sleep_ms(2500); // the answer comes from the host in well under a second
    };
    typed("Salut, Claude!");
    typed("Ce faci?");
    info!("CLAUDE-APP: captura");
    sched::sleep_ms(1000);
    push_key(Key::Escape);
    assert!(proc::wait(app) == 0, "test: aplicatia Claude nu s-a inchis cu 0");
    info!("test: aplicatia Claude OK");
}

/// Claude's tools in the chat window (P6-06): the imitation of the API asks for each tool in turn (list, read, write,
/// write again, run a command, write outside the allowed folders). The keys answer the confirmation boxes: "Nu" to the
/// first write, "Da" to the second, to the command and to sending a file to GitHub (P6-09; the test disk has no token,
/// so gh-trimite says so); the write to /etc is refused without asking. Then the disk is
/// checked here and by tools/after-claude-tools.sh.
#[cfg(feature = "test-claude-tools")]
fn test_claude_tools() {
    use drivers::keyboard::{Key, push_key};
    assert!(net::wait_ready(5000), "test: DHCP nu a dat nicio adresa");
    add_test_root();
    let conf = b"host = test.cyber.local\nport = 18444\naddress = 10.0.2.2\nkey = /etc/claude.key\n";
    let _ = fs::create("/etc/claude.conf", fs::Kind::File);
    fs::write("/etc/claude.conf", 0, conf).expect("test: /etc/claude.conf");
    let _ = fs::create("/etc/claude.key", fs::Kind::File);
    fs::write("/etc/claude.key", 0, b"sk-test-cyber\n").expect("test: cheia");
    let app = proc::spawn_path("/bin/claude-app", &["claude-app"]).expect("test: /bin/claude-app");
    let deadline = arch::x86_64::apic::ticks() + 10 * arch::x86_64::apic::HZ;
    while !ui::top_window().is_some_and(|(o, _)| o == app) {
        assert!(arch::x86_64::apic::ticks() < deadline, "test: fereastra Claude nu se deschide");
        sched::sleep_ms(10);
    }
    for ch in "Fa testul uneltelor".chars() {
        push_key(Key::Char(ch));
        sched::sleep_ms(20);
    }
    push_key(Key::Enter);
    // The app reads these only when it shows a confirmation box, in this order.
    for (k, wait) in [('n', 1500), ('d', 1500), ('d', 4000), ('d', 4000)] {
        sched::sleep_ms(wait);
        push_key(Key::Char(k));
    }
    sched::sleep_ms(4000);
    info!("CLAUDE-TOOLS: captura");
    sched::sleep_ms(1000);
    push_key(Key::Escape);
    assert!(proc::wait(app) == 0, "test: aplicatia Claude nu s-a inchis cu 0");
    let written = fs::read_all("/disk/claude.txt").expect("test: /disk/claude.txt lipseste");
    assert!(written == b"scris de Claude\n", "test: claude.txt are alt continut");
    assert!(fs::read_all("/etc/rau.txt").is_err(), "test: /etc/rau.txt a fost scris");
    info!("test: uneltele lui Claude OK (Nu respectat, Da executat, /etc refuzat)");
}

/// PLAN-OS 4.4 (P6-469), scenario `claude-git`: a small task done end to end by Claude from the OS. The imitation of
/// the API (tools/claude-test-server.py, "Fa testul git") asks for the git tool step by step against the test Git
/// server (tools/git-test-server.py): clone, status, a file written, a branch os/claude, adauga, commit, push. Every
/// write waits for a "Da" (the keys below, one per box: clone, write, branch, adauga, commit, push); `push --da` written
/// by Claude and `push main` are refused without a box; the push box shows what git would send. The cost line is
/// printed after each answer. tools/after-claude-git.sh checks the branch on the server with the real git.
#[cfg(feature = "test-claude-git")]
fn test_claude_git() {
    use drivers::keyboard::{Key, push_key};
    assert!(net::wait_ready(5000), "test: DHCP nu a dat nicio adresa");
    add_test_root();
    let put = |path: &str, data: &[u8]| {
        let _ = fs::remove(path);
        fs::create(path, fs::Kind::File).expect("test: fisier");
        fs::write(path, 0, data).expect("test: fisier");
    };
    put("/etc/claude.conf", b"host = test.cyber.local\nport = 18444\naddress = 10.0.2.2\nkey = /etc/claude.key\npret_intrare = 3\npret_iesire = 15\n");
    put("/etc/claude.key", b"sk-test-cyber\n");
    put("/etc/git.conf", b"ramuri = os/*\ndepozite = https://test.cyber.local:18452/Adriancu91/\ntoken = /etc/git.token\nadresa = 10.0.2.2\n");
    put("/etc/git.token", b"tok-git\n");
    let _ = fs::create("/disk/proiecte", fs::Kind::Dir);
    let app = proc::spawn_path("/bin/claude-app", &["claude-app"]).expect("test: /bin/claude-app");
    let deadline = arch::x86_64::apic::ticks() + 10 * arch::x86_64::apic::HZ;
    while !ui::top_window().is_some_and(|(o, _)| o == app) {
        assert!(arch::x86_64::apic::ticks() < deadline, "test: fereastra Claude nu se deschide");
        sched::sleep_ms(10);
    }
    for ch in "Fa testul git".chars() {
        push_key(Key::Char(ch));
        sched::sleep_ms(20);
    }
    push_key(Key::Enter);
    // One "Da" per confirmation box, in order; the waits leave room for the network (clone, push's dry run).
    for wait in [3000, 5000, 3000, 3000, 3000, 6000] {
        sched::sleep_ms(wait);
        push_key(Key::Char('d'));
    }
    sched::sleep_ms(6000);
    info!("CLAUDE-GIT: captura");
    sched::sleep_ms(1000);
    push_key(Key::Escape);
    assert!(proc::wait(app) == 0, "test: aplicatia Claude nu s-a inchis cu 0");
    let journal = fs::read_all("/disk/proiecte/proba/.git/push-jurnal.txt").expect("test claude-git: niciun push in jurnal");
    assert!(journal.windows(9).any(|w| w == b"os/claude"), "test claude-git: jurnalul push fara os/claude");
    assert!(fs::read_all("/disk/proiecte/proba/de-la-claude.txt").is_ok_and(|d| d == b"scris de Claude in OS\n"), "test claude-git: fisierul scris");
    info!("test: claude-git OK (clone, scriere, ramura, commit, push cu Da; --da si main refuzate)");
}

/// The update command (P6-08) against the imitation of GitHub (tools/update-test-server.py): without a token (the
/// private repository answers 404), with a release whose kernel does not match its sum (nothing may change; before it
/// an interrupted earlier update is imitated, which must be repaired), then the real update and once more (already up
/// to date). tools/after-update.sh then compares the disk with the release files.
/// P6-TUF-28 (coada #26), scenario `seif`: the vault with a TEST password (from a test file, never a real one) and small
/// Argon2 parameters. Create, import a test token (the plain file goes away, the value comes from the vault), list
/// without values, close (memory wiped), a wrong password, one changed byte, a new password.
#[cfg(feature = "test-seif")]
fn test_vault() {
    let put = |p: &str, data: &[u8]| {
        let _ = fs::remove(p);
        fs::create(p, fs::Kind::File).expect("test: fisier nou");
        fs::write(p, 0, data).expect("test: scriere");
    };
    let run = |args: &[&str], what: &str| {
        let mut all = alloc::vec!["seif"];
        all.extend_from_slice(args);
        let id = proc::spawn_path("/bin/seif", &all).expect("test: /bin/seif");
        let code = proc::wait_child(id);
        info!("test: seif ({}) a iesit cu codul {}", what, code);
        code
    };
    let token: &[u8] = b"tok-de-proba-pentru-seif\n";
    put("/disk/github.token", token);
    put("/disk/parola-test.txt", b"parola-de-test-1\n");
    put("/disk/parola-noua.txt", b"alta-parola-de-test\n");
    put("/disk/parola-gresita.txt", b"nu-e-parola-buna\n");
    assert!(run(&["creeaza", "--test", "--parola-din", "/disk/parola-test.txt"], "creeaza") == 0, "test seif: creare");
    assert!(run(&["importa"], "importa") == 0, "test seif: import");
    assert!(fs::kind("/disk/github.token").is_err(), "test seif: fisierul text a ramas");
    assert!(seif::get("/disk/github.token").as_deref() == Some(token), "test seif: valoarea din seif nu e tokenul");
    let file = fs::read_all("/disk/seif.cus").expect("test: /disk/seif.cus");
    assert!(!file.windows(12).any(|w| w == &token[..12]), "test seif: tokenul se vede in clar in seif.cus");
    // A program that does not ask for the secret does not see it (cat opens it without asking).
    let id = proc::spawn_path("/bin/cat", &["cat", "/disk/github.token"]).expect("test: /bin/cat");
    assert!(proc::wait_child(id) != 0, "test seif: cat a citit secretul fara sa-l ceara");
    assert!(run(&["lista"], "lista") == 0, "test seif: lista");
    assert!(run(&["inchide"], "inchide") == 0 && seif::is_closed() && seif::get("/disk/github.token").is_none(), "test seif: inchiderea");
    assert!(run(&["deschide", "--parola-din", "/disk/parola-gresita.txt"], "parola gresita") == 1, "test seif: parola gresita a deschis");
    // One changed byte: refused, nothing read.
    let mut bad = file.clone();
    let at = bad.len() - 20;
    bad[at] ^= 1;
    put("/disk/seif.cus", &bad);
    assert!(run(&["deschide", "--parola-din", "/disk/parola-test.txt"], "un octet schimbat") == 1 && seif::is_closed(), "test seif: un seif schimbat s-a deschis");
    put("/disk/seif.cus", &file);
    assert!(run(&["deschide", "--parola-din", "/disk/parola-test.txt"], "deschide") == 0, "test seif: deschidere");
    assert!(run(&["schimba-parola", "--parola-din", "/disk/parola-noua.txt"], "schimba-parola") == 0, "test seif: schimbarea parolei");
    assert!(run(&["inchide"], "inchide din nou") == 0, "test seif: inchidere");
    assert!(run(&["deschide", "--parola-din", "/disk/parola-test.txt"], "parola veche") == 1, "test seif: parola veche merge inca");
    assert!(run(&["deschide", "--parola-din", "/disk/parola-noua.txt"], "parola noua") == 0, "test seif: parola noua nu merge");
    assert!(seif::get("/disk/github.token").as_deref() == Some(token), "test seif: tokenul s-a pierdut la schimbarea parolei");
    // P6-356: a write stopped between removing the old file and renaming the new one leaves only `seif.cus.nou` (already
    // checked): the next search puts it back, and it opens with the same password.
    assert!(run(&["inchide"], "inchide inainte de .nou") == 0, "test seif: inchidere inainte de .nou");
    let saved = fs::read_all("/disk/seif.cus").expect("test seif: seif.cus");
    fs::rename("/disk/seif.cus", "/disk/seif.cus.nou").expect("test seif: redenumire in .nou");
    assert!(seif::status() == 1, "test seif: seif.cus.nou ramas singur nu a fost pus la loc");
    assert!(fs::read_all("/disk/seif.cus").as_deref() == Ok(&saved[..]) && fs::kind("/disk/seif.cus.nou").is_err(), "test seif: .nou pus gresit");
    assert!(run(&["deschide", "--parola-din", "/disk/parola-noua.txt"], "dupa .nou") == 0, "test seif: dupa .nou nu se deschide");
    serial_println!("test: seif .nou pus la loc OK");

    // Step 3: closing by itself. `inchide-dupa 5` saves the setting and sets the kernel's limit; a short limit (test
    // only) closes the unused vault at the next status question, as the desktop asks every 30 s.
    let _ = fs::create("/disk/config", fs::Kind::Dir);
    assert!(run(&["inchide-dupa", "5"], "inchide-dupa 5") == 0 && seif::idle_ms() == 300_000, "test seif: inchide-dupa 5");
    let set = fs::read_all("/disk/config/settings.toml").unwrap_or_default();
    assert!(set.windows(23).any(|w| w == b"seif_inchide_dupa = \"5\""), "test seif: setarea nu e salvata");
    assert!(run(&["inchide-dupa", "x"], "inchide-dupa x") == 2, "test seif: inchide-dupa x");
    seif::set_idle_ms(300);
    sched::sleep_ms(500);
    assert!(seif::status() == 1 && seif::is_closed(), "test seif: nu s-a inchis singur");
    seif::set_idle_ms(0);
    serial_println!("test: seif inchis singur OK");

    // Step 3: the password window. A wrong password: refused, the window stays; the right one (typed after Tab shows
    // the letters): opened, the window ends with 0. Not needed when the vault is open.
    use drivers::keyboard::{Key, push_key};
    let typ = |text: &str| {
        for ch in text.chars() {
            push_key(Key::Char(ch));
            sched::sleep_ms(15);
        }
    };
    let wait_for = |what: &str, ok: &dyn Fn() -> bool| {
        let deadline = arch::x86_64::apic::ticks() + 20 * arch::x86_64::apic::HZ;
        while !ok() {
            assert!(arch::x86_64::apic::ticks() < deadline, "test seif: {}", what);
            sched::sleep_ms(20);
        }
    };
    let win = proc::spawn_path("/bin/seif", &["seif", "fereastra"]).expect("test: seif fereastra");
    wait_for("fereastra de parola nu porneste", &|| ui::top_window().is_some_and(|(o, _)| o == win));
    sched::sleep_ms(300);
    typ("parola-gresita");
    push_key(Key::Enter);
    sched::sleep_ms(2500);
    assert!(seif::is_closed() && ui::top_window().is_some_and(|(o, _)| o == win), "test seif: parola gresita a deschis sau a inchis fereastra");
    typ("alta-parola");
    serial_println!("SEIF: captura");
    sched::sleep_ms(1500);
    push_key(Key::Tab);
    typ("-de-test");
    push_key(Key::Enter);
    assert!(proc::wait(win) == 0 && !seif::is_closed(), "test seif: fereastra nu a deschis seiful cu parola buna");
    assert!(seif::get("/disk/github.token").as_deref() == Some(token), "test seif: tokenul dupa fereastra");
    assert!(run(&["fereastra"], "fereastra cu seiful deschis") == 0, "test seif: fereastra cand seiful e deschis");
    serial_println!("test: seif fereastra OK");
    // The desktop starts the window by itself when a closed vault exists.
    seif::close();
    let desktop = proc::spawn_path("/bin/desktop", &["desktop"]).expect("test: desktop");
    let top_name = || ui::top_window().and_then(|(o, _)| proc::list().into_iter().find(|(id, _)| *id == o).map(|(_, n)| n));
    wait_for("desktopul nu porneste fereastra seifului", &|| top_name().as_deref() == Some("seif"));
    let shown = ui::top_window().map(|(o, _)| o).unwrap_or(0);
    push_key(Key::Escape);
    assert!(proc::wait(shown) == 1 && seif::is_closed(), "test seif: Esc (mai tarziu) nu iese cu 1");
    proc::kill(desktop);
    proc::wait(desktop);
    serial_println!("test: seif la pornirea desktopului OK");
    serial_println!("test: seif OK");
}

/// P6-TUF-74 (coada #73), scenario `profil`: the profile from the terminal (name, colour, a picture made 96 x 96 BMP,
/// back to the initials, the greeting off and on), what the live panel gets (`profil` in puls.json, null when the
/// profile says no), the desktop greeting with the picture (screenshot), then the window: Down twice, Enter (the next
/// colour), Ctrl+S saves, Esc closes.
#[cfg(feature = "test-profil")]
fn test_profile() {
    use drivers::keyboard::{Key, push_key};
    let _ = fs::create("/disk/config", fs::Kind::Dir);
    let _ = fs::remove("/disk/config/settings.toml");
    let run = |args: &[&str]| -> i64 {
        let mut all = alloc::vec!["profil"];
        all.extend_from_slice(args);
        let id = proc::spawn_path("/bin/profil", &all).expect("test: /bin/profil");
        proc::wait(id)
    };
    let read = || alloc::string::String::from_utf8_lossy(&fs::read_all("/disk/config/settings.toml").unwrap_or_default()).into_owned();
    let has = |k: &str, v: &str| read().contains(&alloc::format!("{} = \"{}\"", k, v));
    assert!(run(&["nume", "Ana", "Maria"]) == 0 && has("nume", "Ana Maria"), "test profil: numele: {:?}", read());
    assert!(run(&["culoare", "verde"]) == 0 && has("culoare_profil", "verde"), "test profil: culoarea");
    assert!(run(&["culoare", "turcoaz"]) == 2, "test profil: o culoare necunoscuta nu iese cu 2");
    assert!(run(&["poza", "/ajutor/capturi/calculator.png"]) == 0 && has("poza", "/ajutor/capturi/calculator.png"), "test profil: poza");
    let bmp = fs::read_all("/disk/config/profil.bmp").unwrap_or_default();
    assert!(bmp.len() == 54 + 96 * 96 * 3 && &bmp[..2] == b"BM", "test profil: profil.bmp are {} octeti", bmp.len());
    assert!(run(&["poza", "/nu/exista.png"]) == 1 && has("poza", "/ajutor/capturi/calculator.png"), "test profil: o poza lipsa a schimbat ceva");
    assert!(run(&["salut", "nu"]) == 0 && has("salut", "nu") && run(&["salut", "da"]) == 0, "test profil: salutul");
    assert!(run(&["arata"]) == 0, "test profil: arata");
    // The panel: the name and colour in the pulse; nothing when the profile says no.
    assert!(servicii::profile_for_panel() == Some(("Ana Maria".into(), "verde".into())), "test profil: pentru panou: {:?}", servicii::profile_for_panel());
    let sum = shell::live::Summary::default();
    let puls = shell::live::puls_text("s-test", 1, 1, &sum, None);
    assert!(puls.contains("\"profil\":{\"nume\":\"Ana Maria\",\"culoare\":\"verde\"}"), "test profil: puls.json: {}", puls);
    assert!(run(&["panou", "nu"]) == 0 && servicii::profile_for_panel().is_none(), "test profil: panou nu");
    assert!(shell::live::puls_text("s-test", 1, 1, &sum, None).contains("\"profil\":null"), "test profil: puls.json fara profil");
    assert!(run(&["panou", "da"]) == 0, "test profil: panou da");
    serial_println!("test: profil: terminal, poza 96x96, panou OK");

    // The desktop greets with the picture.
    let desktop = proc::spawn_path("/bin/desktop", &["desktop"]).expect("test: desktop");
    sched::sleep_ms(2500);
    serial_println!("PROFIL: captura desktop");
    sched::sleep_ms(1500);
    proc::kill(desktop);
    proc::wait(desktop);

    // The window: Down, Down (Culoare), Enter -> the colour after verde (portocaliu), Ctrl+S, Esc.
    let win = proc::spawn_path("/bin/profil", &["profil"]).expect("test: profil");
    let deadline = arch::x86_64::apic::ticks() + 20 * arch::x86_64::apic::HZ;
    while !ui::top_window().is_some_and(|(o, _)| o == win) {
        assert!(arch::x86_64::apic::ticks() < deadline, "test profil: fereastra nu porneste");
        sched::sleep_ms(20);
    }
    sched::sleep_ms(300);
    for k in [Key::Down, Key::Down, Key::Enter] {
        push_key(k);
        sched::sleep_ms(120);
    }
    serial_println!("PROFIL: captura fereastra");
    sched::sleep_ms(1500);
    push_key(Key::Ctrl('s'));
    sched::sleep_ms(500);
    push_key(Key::Escape);
    assert!(proc::wait(win) == 0, "test profil: fereastra nu iese cu 0");
    assert!(has("culoare_profil", "portocaliu") && has("nume", "Ana Maria"), "test profil: fereastra nu a salvat: {:?}", read());
    serial_println!("test: profil OK");
}

/// P6-TUF-34 (coada #32), scenario `prima-pornire`: a start with no settings. `desktop pornire` opens the first-start
/// steps; Esc (later) saves nothing; the second time: Romanian keyboard, time zone +3, a name, Termina; the settings
/// have the three lines and the desktop greets. With settings saved, `desktop pornire` does not show the steps again.
#[cfg(feature = "test-prima-pornire")]
fn test_first_start() {
    use drivers::keyboard::{Key, push_key};
    for p in ["/usb/config/settings.toml", "/disk/config/settings.toml"] {
        let _ = fs::remove(p);
    }
    let _ = fs::create("/disk/config", fs::Kind::Dir);
    let wait_for = |what: &str, ok: &dyn Fn() -> bool| {
        let deadline = arch::x86_64::apic::ticks() + 20 * arch::x86_64::apic::HZ;
        while !ok() {
            assert!(arch::x86_64::apic::ticks() < deadline, "test prima pornire: {}", what);
            sched::sleep_ms(20);
        }
    };
    let top_name = || ui::top_window().and_then(|(o, _)| proc::list().into_iter().find(|(id, _)| *id == o).map(|(_, n)| n));
    let key = |k: Key| {
        push_key(k);
        sched::sleep_ms(120);
    };
    let read = || alloc::string::String::from_utf8_lossy(&fs::read_all("/disk/config/settings.toml").unwrap_or_default()).into_owned();
    let desktop = proc::spawn_path("/bin/desktop", &["desktop", "pornire"]).expect("test: desktop");
    wait_for("pasii primei porniri nu apar", &|| top_name().as_deref() == Some("prima-pornire"));
    sched::sleep_ms(300);
    let steps = ui::top_window().map(|(o, _)| o).unwrap_or(0);
    key(Key::Escape);
    assert!(proc::wait(steps) == 1 && fs::kind("/disk/config/settings.toml").is_err(), "test prima pornire: Esc a salvat ceva");
    proc::kill(desktop);
    proc::wait(desktop);

    let desktop = proc::spawn_path("/bin/desktop", &["desktop", "pornire"]).expect("test: desktop");
    wait_for("pasii nu apar a doua oara", &|| top_name().as_deref() == Some("prima-pornire"));
    sched::sleep_ms(300);
    let steps = ui::top_window().map(|(o, _)| o).unwrap_or(0);
    key(Key::Char('2'));
    key(Key::Char('1')); // Romanian after all
    key(Key::Enter);
    key(Key::Right); // +2 -> +3
    key(Key::Enter);
    for ch in "Proba Test".chars() {
        key(Key::Char(ch));
    }
    key(Key::Enter);
    key(Key::Enter); // the network page
    sched::sleep_ms(300);
    serial_println!("PRIMA-PORNIRE: captura");
    sched::sleep_ms(1500);
    key(Key::Enter); // Termina
    assert!(proc::wait(steps) == 0, "test prima pornire: Termina nu iese cu 0");
    let t = read();
    assert!(t.contains("tastatura = \"ro\"") && t.contains("fus_orar = \"+3\"") && t.contains("nume = \"Proba Test\""), "test prima pornire: setarile: {:?}", t);
    proc::kill(desktop);
    proc::wait(desktop);

    // With settings: no steps; the desktop greets by name.
    let desktop = proc::spawn_path("/bin/desktop", &["desktop", "pornire"]).expect("test: desktop");
    sched::sleep_ms(2500);
    assert!(top_name().as_deref() != Some("prima-pornire"), "test prima pornire: pasii au aparut desi exista setari");
    proc::kill(desktop);
    proc::wait(desktop);
    serial_println!("test: prima pornire OK");
}

/// P6-TUF-33 (coada #31), scenario `ajutor`: the help pages. Every page has a title, search words and a program that
/// exists; the terminal commands (list, a shortened subject, a search, an unknown subject); the window: typing searches,
/// Enter starts the page's program (`seif`, which prints the vault's state), Esc twice closes.
#[cfg(feature = "test-ajutor")]
fn test_help() {
    use drivers::keyboard::{Key, push_key};
    let names: alloc::vec::Vec<_> = fs::list("/ajutor").expect("test ajutor: /ajutor").into_iter().filter(|(n, _)| n.ends_with(".txt")).collect();
    assert!(names.len() >= 30, "test ajutor: doar {} pagini", names.len());
    // P6-TUF-71: every picture in /ajutor/capturi belongs to a page, and most pages have one.
    let shots = fs::list("/ajutor/capturi").expect("test ajutor: /ajutor/capturi");
    for (s, _) in &shots {
        let stem = s.strip_suffix(".png").expect("test ajutor: o captura fara .png");
        assert!(names.iter().any(|(n, _)| n.strip_suffix(".txt") == Some(stem)), "test ajutor: captura {} fara pagina", s);
    }
    assert!(shots.len() * 4 >= names.len() * 3, "test ajutor: doar {} capturi la {} pagini", shots.len(), names.len());
    for (n, _) in &names {
        let text = alloc::string::String::from_utf8(fs::read_all(&alloc::format!("/ajutor/{}", n)).expect("test ajutor: pagina")).expect("test ajutor: text");
        assert!(text.starts_with("# ") && text.contains("\ncuvinte: "), "test ajutor: {}: fara titlu sau cuvinte", n);
        let prog = text.lines().find_map(|l| l.strip_prefix("program:")).map(str::trim).unwrap_or("");
        let bin = prog.split(' ').next().unwrap_or("");
        assert!(bin.is_empty() || fs::kind(&alloc::format!("/bin/{}", bin)).is_ok(), "test ajutor: {}: programul {} nu exista", n, bin);
    }
    serial_println!("test: ajutor: {} pagini, toate cu programe care exista; {} capturi", names.len(), shots.len());
    let run = |args: &[&str]| -> i64 {
        let mut all = alloc::vec!["ajutor"];
        all.extend_from_slice(args);
        let id = proc::spawn_path("/bin/ajutor", &all).expect("test: /bin/ajutor");
        proc::wait(id)
    };
    assert!(run(&["lista"]) == 0, "test ajutor: lista");
    assert!(run(&["fis"]) == 0, "test ajutor: fis");
    assert!(run(&["cauta", "parola"]) == 0, "test ajutor: cauta parola");
    assert!(run(&["nimicxyz"]) == 1, "test ajutor: un subiect necunoscut nu iese cu 1");
    let wait_for = |what: &str, ok: &dyn Fn() -> bool| {
        let deadline = arch::x86_64::apic::ticks() + 20 * arch::x86_64::apic::HZ;
        while !ok() {
            assert!(arch::x86_64::apic::ticks() < deadline, "test ajutor: {}", what);
            sched::sleep_ms(20);
        }
    };
    let win = proc::spawn_path("/bin/ajutor", &["ajutor"]).expect("test: ajutor");
    wait_for("fereastra nu porneste", &|| ui::top_window().is_some_and(|(o, _)| o == win));
    sched::sleep_ms(300);
    for ch in "seif".chars() {
        push_key(Key::Char(ch));
        sched::sleep_ms(30);
    }
    sched::sleep_ms(400);
    serial_println!("AJUTOR: captura");
    sched::sleep_ms(1500);
    push_key(Key::Enter);
    sched::sleep_ms(1500);
    push_key(Key::Escape);
    sched::sleep_ms(100);
    push_key(Key::Escape);
    assert!(proc::wait(win) == 0, "test ajutor: fereastra nu iese cu 0");
    serial_println!("test: ajutor OK");
}

/// P6-TUF-27 (coada #25), scenario `drepturi-aplicatii`: the rights of installed modules, set by the kernel from outside.
/// A module installed before P6-TUF-27 gets, once, its rights of before ("toate"). The test module `drepturi` asks for
/// `retea` and `fisiere:/disk/documente:citire`: without approval it gets only its own folder; approved, exactly those;
/// version 2 asks for `procese` too and starts with the old rights until that is approved. The file with the approved
/// rights, the other folders and the secrets stay hidden from it.
/// P6-TUF-40 (coada #38): the start-up manager. The shell's `servicii` turns one off and on in the settings file (every
/// other line kept; the safety ones refused); then Setari > Pornire: the first press asks "Sigur?", the second saves,
/// and the kernel reads the same key.
/// P6-TUF-41 (coada #39): backups on the FAT32 test disk (`/disk` plays the stick): the black list, the rotation
/// rule, a copy made and checked, one damaged byte / a cut copy / a copy without GATA.txt / a path with `..` refused,
/// one file and then all put back (the old ones in the trash), 8 copies -> 7, a full disk refuses to start.
/// P6-TUF-44 (coada #42), scenario `kronos-fereastra`: `kronos --fereastra` with the tiny model: two questions typed in
/// the window (Enter asks), both exchanges in the history and drawn as bubbles (screenshot); "Sterge conversatia"
/// pressed once only asks, the second press moves the history aside; Esc closes with 0. `kronos-chat` starts it too.
/// P6-TUF-45 (coada #43), scenario `editor-fisiere`: the editor's file list and its trash. Saving over a file puts the
/// version from before in `/disk/.cos/editor/<ora>/...` (once per open file); Ctrl+O lists the folder (Tab = stick /
/// disc, the typed start of a name picks the row, Enter goes into a folder or opens); Save as onto another file asks a
/// second Enter and that file's old version goes to the trash too.
/// P6-TUF-48 (coada #46), scenario `teme`: Setari > Aspect: "schimba" on Tema and on Marimea textului, Salveaza; the
/// window frames turn light at once, the settings file gets `tema = "luminos"` and `text = "mare"`, the desktop redraws
/// itself in the light colours with big letters; the Start menu open on it is the screenshot.
#[cfg(feature = "test-teme")]
fn test_themes() {
    use drivers::keyboard::{Key, push_key};
    use input::{MouseEvent, push_mouse};
    let wait_for = |what: &str, ok: &dyn Fn() -> bool| {
        let deadline = arch::x86_64::apic::ticks() + 10 * arch::x86_64::apic::HZ;
        while !ok() {
            assert!(arch::x86_64::apic::ticks() < deadline, "test teme: {}", what);
            sched::sleep_ms(50);
        }
    };
    let top_named = |name: &str| -> Option<u64> {
        let (owner, _) = ui::top_window()?;
        proc::list().into_iter().find(|(id, n)| *id == owner && n == name).map(|(id, _)| id)
    };
    let click = |x: usize, y: usize| {
        let (cx, cy) = ui::cursor().expect("test: serverul grafic nu merge");
        push_mouse(MouseEvent { dx: (x as isize - cx as isize) as i16, dy: (y as isize - cy as isize) as i16, buttons: 0 });
        push_mouse(MouseEvent { dx: 0, dy: 0, buttons: 1 });
        push_mouse(MouseEvent { dx: 0, dy: 0, buttons: 0 });
        sched::sleep_ms(500);
    };
    assert!(!ui::server::light(), "test teme: tema luminoasa inainte de alegere");
    let desktop = proc::spawn_path("/bin/desktop", &["desktop"]).expect("test: /bin/desktop");
    sched::sleep_ms(1500);
    let settings = proc::spawn_path("/bin/settings", &["settings", "aspect"]).expect("test: settings");
    wait_for("setarile nu pornesc", &|| top_named("settings").is_some());
    sched::sleep_ms(500);
    let (_, (sx, sy)) = ui::top_window().expect("test: fara fereastra");
    // Rows 0 (Tema) and 1 (Marimea textului): "schimba" at x 600..704; Salveaza at (570, 394), 134 x 30.
    click(sx + 650, sy + 80 + 19);
    click(sx + 650, sy + 80 + 50 + 19);
    click(sx + 637, sy + 409);
    wait_for("ramele nu trec pe tema luminoasa", &|| ui::server::light());
    let mut buf = [0u8; 2048];
    let n = fs::read("/disk/config/settings.toml", 0, &mut buf).expect("test: setarile nu sunt pe disc");
    let text = core::str::from_utf8(&buf[..n]).unwrap_or("");
    assert!(text.contains("tema = \"luminos\"") && text.contains("text = \"mare\""), "test teme: setarile salvate: {}", text);
    serial_println!("test: teme: tema si textul salvate, ramele luminoase");
    push_key(Key::Escape);
    assert!(proc::wait(settings) == 0, "test teme: Esc nu inchide setarile");
    sched::sleep_ms(3000); // the desktop reads the look every 2 s
    // The big Start button: 5 letters at scale 3 + 24 = 114 px wide, from x 4.
    let (_, h) = ui::screen_size().expect("test: fara ecran");
    click(4 + 50, h - 16);
    sched::sleep_ms(500);
    serial_println!("TEME: captura");
    sched::sleep_ms(1500); // the harness saves the screen now
    proc::kill(desktop);
    proc::wait(desktop);
    // P6-708 (C-215 (A), "chatul pe paleta temei"): Kronos's window follows the light theme too. Without a model it
    // stays open with the reason (P6-566): its background is the light theme's, not a single pixel of the dark one.
    let kronos = proc::spawn_path("/bin/kronos", &["kronos", "--dosar", "/disk/fara-model", "--fereastra"]).expect("test: /bin/kronos");
    wait_for("fereastra lui Kronos nu se deschide", &|| ui::top_window().is_some_and(|(o, _)| o == kronos));
    sched::sleep_ms(1500);
    let (_, (wx, wy)) = ui::top_window().expect("test: fara fereastra");
    let pixel = |x: usize, y: usize| gfx::console::with_console(|c| c.as_mut().and_then(|c| c.framebuffer().pixel(x, y)));
    let (mut light, mut dark) = (0usize, 0usize);
    for y in (wy + 4..wy + 596).step_by(4) {
        for x in (wx + 4..wx + 956).step_by(4) {
            match pixel(x, y) {
                Some(0xD4DCE4) => light += 1,
                Some(0x060B1A) => dark += 1,
                _ => {}
            }
        }
    }
    serial_println!("kronos: fereastra pe tema luminoasa: {} puncte de fond luminos, {} de fond intunecat", light, dark);
    assert!(light > 10_000 && dark == 0, "test teme: fereastra lui Kronos nu e pe tema luminoasa ({} / {})", light, dark);
    // RO74-3 (hub e25-revizie-os T74): the small grey text is the darker grey (4.78 : 1 on the background), not the old one.
    let (mut grey, mut old_grey) = (0usize, 0usize);
    for y in wy..wy + 600 {
        for x in wx..wx + 960 {
            match pixel(x, y) {
                Some(0x525E6A) => grey += 1,
                Some(0x707C8A) => old_grey += 1,
                _ => {}
            }
        }
    }
    serial_println!("kronos: fereastra pe tema luminoasa: {} puncte de gri nou, {} de gri vechi (RO74-3)", grey, old_grey);
    assert!(grey > 0 && old_grey == 0, "test teme: textul gri al lui Kronos pe tema luminoasa ({} / {})", grey, old_grey);
    serial_println!("TEME: kronos");
    sched::sleep_ms(1500);
    push_key(Key::Escape);
    assert!(proc::wait(kronos) == 4, "test teme: fara model, fereastra lui Kronos trebuia codul 4");
    serial_println!("test: teme: fereastra lui Kronos pe tema luminoasa OK");
    serial_println!("test: teme OK");
}

/// P6-TUF-49 (coada #47), scenario `diacritice`: ă â î ș ț typed in the apps. The launcher finds Setari from "setări",
/// the settings find Tema from "temă", the manual finds pages from "tastatură"; a letter with a diacritic typed on the
/// desktop opens the launcher with it; the editor writes a file named with diacritics and its text, in UTF-8, read back
/// the same (FAT long name both ways); the editor with that text is the screenshot.
#[cfg(feature = "test-diacritice")]
fn test_diacritics() {
    use alloc::string::String;
    use drivers::keyboard::{Key, push_key};
    let wait_for = |what: &str, ok: &dyn Fn() -> bool| {
        let deadline = arch::x86_64::apic::ticks() + 10 * arch::x86_64::apic::HZ;
        while !ok() {
            assert!(arch::x86_64::apic::ticks() < deadline, "test diacritice: {}", what);
            sched::sleep_ms(50);
        }
    };
    let top_named = |name: &str| -> Option<u64> {
        let (owner, _) = ui::top_window()?;
        proc::list().into_iter().find(|(id, n)| *id == owner && n == name).map(|(id, _)| id)
    };
    let typed = |s: &str| {
        for c in s.chars() {
            push_key(Key::Char(c));
            sched::sleep_ms(120);
        }
        sched::sleep_ms(400);
    };
    let close = |id: u64| {
        proc::kill(id);
        proc::wait(id);
        sched::sleep_ms(300);
    };
    // 1. The launcher, the settings and the manual: searches with diacritics.
    for (path, words) in [("/bin/lansator", "setări"), ("/bin/settings", "temă"), ("/bin/ajutor", "tastatură")] {
        let name = path.rsplit('/').next().unwrap_or(path);
        let id = proc::spawn_path(path, &[name]).expect("test diacritice: program");
        wait_for("programul nu porneste", &|| top_named(name).is_some());
        sched::sleep_ms(300);
        typed(words);
        close(id);
    }
    // 2. A letter with a diacritic typed on the desktop opens the launcher with it.
    let desktop = proc::spawn_path("/bin/desktop", &["desktop"]).expect("test: /bin/desktop");
    sched::sleep_ms(1500);
    push_key(Key::Char('ș'));
    wait_for("litera ș pe desktop nu deschide lansatorul", &|| top_named("lansator").is_some());
    sched::sleep_ms(500);
    close(top_named("lansator").unwrap_or(0));
    close(desktop);
    // 3. The editor: a file named with diacritics, its text in UTF-8.
    let path = "/disk/însemnări.txt";
    let text = "Știință și țară în ăst an: Ă Â Î Ș Ț";
    let ed = proc::spawn_path("/bin/editor", &["editor", path]).expect("test: /bin/editor");
    wait_for("editorul nu porneste", &|| top_named("editor").is_some());
    sched::sleep_ms(500);
    typed(text);
    push_key(Key::Ctrl('s'));
    wait_for("editorul nu salveaza", &|| fs::read_all(path).is_ok_and(|d| !d.is_empty()));
    let back = String::from_utf8(fs::read_all(path).unwrap_or_default()).unwrap_or_default();
    assert!(back.trim_end() == text, "test diacritice: textul citit inapoi: {:?}", back);
    let listed = fs::list("/disk").unwrap_or_default();
    assert!(listed.iter().any(|(n, _)| n == "însemnări.txt"), "test diacritice: numele lung lipseste din /disk");
    serial_println!("test: diacritice: {} ({} octeti) salvat si citit inapoi la fel", path, back.len());
    sched::sleep_ms(300);
    serial_println!("DIACRITICE: captura");
    sched::sleep_ms(1500); // the harness saves the screen now
    close(ed);
    serial_println!("test: diacritice OK");
}

/// P6-TUF-50 (coada #48), scenario `f1`: F1 opens the manual at the page of the program in front: the editor's (the
/// screenshot), the settings' (`setari`), the desktop's when only the desktop is open; a program with no page gets the
/// manual's own page. The program in front never sees the F1 key.
#[cfg(feature = "test-f1")]
fn test_f1_help() {
    use drivers::keyboard::{Key, push_key};
    let wait_for = |what: &str, ok: &dyn Fn() -> bool| {
        let deadline = arch::x86_64::apic::ticks() + 10 * arch::x86_64::apic::HZ;
        while !ok() {
            assert!(arch::x86_64::apic::ticks() < deadline, "test f1: {}", what);
            sched::sleep_ms(50);
        }
    };
    let top_named = |name: &str| -> Option<u64> {
        let (owner, _) = ui::top_window()?;
        proc::list().into_iter().find(|(id, n)| *id == owner && n == name).map(|(id, _)| id)
    };
    let close = |id: u64| {
        proc::kill(id);
        proc::wait(id);
        sched::sleep_ms(400);
    };
    let help = |shot: bool| {
        push_key(Key::F1);
        wait_for("F1 nu deschide ajutorul", &|| top_named("ajutor").is_some());
        sched::sleep_ms(800);
        if shot {
            serial_println!("F1: captura");
            sched::sleep_ms(1500); // the harness saves the screen now
        }
        close(top_named("ajutor").unwrap_or(0));
    };
    let desktop = proc::spawn_path("/bin/desktop", &["desktop"]).expect("test: /bin/desktop");
    sched::sleep_ms(1500);
    for (path, shot) in [("/bin/editor", true), ("/bin/settings", false)] {
        let name = path.rsplit('/').next().unwrap_or(path);
        let id = proc::spawn_path(path, &[name]).expect("test f1: program");
        wait_for("programul nu porneste", &|| top_named(name).is_some());
        sched::sleep_ms(500);
        help(shot);
        assert!(proc::list().iter().any(|(i, _)| *i == id), "test f1: programul din fata s-a inchis");
        close(id);
    }
    help(false); // only the desktop is open
    close(desktop);
    let id = proc::spawn_path("/bin/ajutor", &["ajutor", "pentru", "zzz"]).expect("test: /bin/ajutor");
    wait_for("ajutor pentru zzz nu porneste", &|| top_named("ajutor").is_some());
    sched::sleep_ms(500);
    close(id);
    serial_println!("test: f1 OK");
}

/// P6-TUF-52 (coada #50), scenario `tabele`: tests/disk/tabele/vanzari.csv (`;`, decimal commas, a quoted field with
/// `;`, quotes and a line break, an empty number, diacritics): a click on "Suma" sorts as numbers up, again down;
/// "brasov" filters to the 2 rows of Brașov; Ctrl+S writes exactly those, in that order, to vanzari-vedere.csv;
/// Esc clears the filter (screenshot of the sorted table), Esc closes. vechi.csv (Windows-1250) opens with ș.
#[cfg(feature = "test-tabele")]
fn test_tables() {
    use alloc::string::String;
    use drivers::keyboard::{Key, push_key};
    use input::{MouseEvent, push_mouse};
    let wait_for = |what: &str, ok: &dyn Fn() -> bool| {
        let deadline = arch::x86_64::apic::ticks() + 10 * arch::x86_64::apic::HZ;
        while !ok() {
            assert!(arch::x86_64::apic::ticks() < deadline, "test tabele: {}", what);
            sched::sleep_ms(50);
        }
    };
    let top_named = |name: &str| -> Option<u64> {
        let (owner, _) = ui::top_window()?;
        proc::list().into_iter().find(|(id, n)| *id == owner && n == name).map(|(id, _)| id)
    };
    let click = |x: usize, y: usize| {
        let (cx, cy) = ui::cursor().expect("test: serverul grafic nu merge");
        push_mouse(MouseEvent { dx: (x as isize - cx as isize) as i16, dy: (y as isize - cy as isize) as i16, buttons: 0 });
        push_mouse(MouseEvent { dx: 0, dy: 0, buttons: 1 });
        push_mouse(MouseEvent { dx: 0, dy: 0, buttons: 0 });
        sched::sleep_ms(600);
    };
    let t = proc::spawn_path("/bin/tabele", &["tabele", "/disk/vanzari.csv"]).expect("test: /bin/tabele");
    wait_for("tabelele nu pornesc", &|| top_named("tabele").is_some());
    sched::sleep_ms(500);
    let (_, (sx, sy)) = ui::top_window().expect("test: fara fereastra");
    // The header row is at y 40..60; the first column ("Suma") starts at x 46.
    click(sx + 60, sy + 50);
    click(sx + 60, sy + 50);
    for c in "brasov".chars() {
        push_key(Key::Char(c));
        sched::sleep_ms(150);
    }
    sched::sleep_ms(400);
    push_key(Key::Ctrl('s'));
    let saved = "/disk/vanzari-vedere.csv";
    wait_for("Ctrl+S nu salveaza vederea", &|| fs::read_all(saved).is_ok_and(|d| !d.is_empty()));
    let text = String::from_utf8(fs::read_all(saved).unwrap_or_default()).unwrap_or_default();
    let want = "Suma;Oraș;Produs;Observații\r\n99,9;Brașov;Pere;\r\n-5;Brașov;Struguri;retur\r\n";
    assert!(text == want, "test tabele: vederea salvata: {:?}", text);
    serial_println!("test: tabele: vederea filtrata si sortata salvata corect ({} octeti)", text.len());
    push_key(Key::Escape);
    sched::sleep_ms(600);
    serial_println!("TABELE: captura");
    sched::sleep_ms(1500); // the harness saves the screen now
    push_key(Key::Escape);
    assert!(proc::wait(t) == 0, "test tabele: Esc nu inchide");
    let old = proc::spawn_path("/bin/tabele", &["tabele", "/disk/vechi.csv"]).expect("test: /bin/tabele");
    wait_for("vechi.csv nu se deschide", &|| top_named("tabele").is_some());
    sched::sleep_ms(300);
    proc::kill(old);
    proc::wait(old);
    serial_println!("test: tabele OK");
}

/// P6-TUF-121 (laborator L1), scenario `documente-suita`: the office suite's sample documents (`.sdoc`, from the hub's
/// `suita-os/formate/probe/docs/`, on the test disk in /disk/suita) opened and saved with no change are the same JSON;
/// the three bad files are refused and, opened in the window, not written over. In the window, the title of
/// `bogat.sdoc` gets " (OS)" and is saved: only that block differs from the original, the rest of the file is the
/// same; a fixed block (the table of contents) does not take letters (screenshot).
#[cfg(feature = "test-documente-suita")]
fn test_documents_suite() {
    use alloc::string::String;
    use alloc::vec::Vec;
    use drivers::keyboard::{Key, push_key};
    let wait_for = |what: &str, ok: &dyn Fn() -> bool| {
        let deadline = arch::x86_64::apic::ticks() + 10 * arch::x86_64::apic::HZ;
        while !ok() {
            assert!(arch::x86_64::apic::ticks() < deadline, "test documente-suita: {}", what);
            sched::sleep_ms(50);
        }
    };
    let top_named = |name: &str| -> Option<u64> {
        let (owner, _) = ui::top_window()?;
        proc::list().into_iter().find(|(id, n)| *id == owner && n == name).map(|(id, _)| id)
    };
    let run = |args: &[&str]| -> i64 {
        let app = proc::spawn_path("/bin/documente", args).expect("test: /bin/documente");
        proc::wait(app)
    };
    let dir = "/disk/suita";
    let good = ["minim", "gol", "bogat", "bogat.salvat-de-suita", "ciudat", "ciudat.salvat-de-suita", "golit-nod-necunoscut",
        "golit-semn-necunoscut", "golit-text-gol"];
    let paths: Vec<String> = good.iter().map(|n| alloc::format!("{}/{}.sdoc", dir, n)).collect();
    let mut args: Vec<&str> = alloc::vec!["documente", "--verifica"];
    args.extend(paths.iter().map(String::as_str));
    assert!(run(&args) == 0, "test documente-suita: un document se schimba la salvare");
    serial_println!("test: documente-suita: {} documente la fel dupa salvare", good.len());
    for bad in ["refuzat-alt-format", "refuzat-fara-doc", "refuzat-nu-e-json"] {
        let f = alloc::format!("{}/{}.sdoc", dir, bad);
        assert!(run(&["documente", "--verifica", &f]) == 2, "test documente-suita: {} nu e refuzat", bad);
        let before = fs::read_all(&f).unwrap_or_default();
        assert!(run(&["documente", &f]) == 2, "test documente-suita: fereastra deschide {}", bad);
        assert!(fs::read_all(&f).unwrap_or_default() == before, "test documente-suita: {} scris peste", bad);
    }
    serial_println!("test: documente-suita: cele 3 fisiere gresite refuzate, nescrise");
    let work = "/disk/suita/lucru.sdoc";
    let original = fs::read_all("/disk/suita/bogat.sdoc").expect("test: bogat.sdoc");
    let _ = fs::remove(work);
    fs::create(work, fs::Kind::File).expect("test documente-suita: lucru.sdoc");
    fs::write(work, 0, &original).expect("test documente-suita: scriere");
    let d = proc::spawn_path("/bin/documente", &["documente", work]).expect("test: /bin/documente");
    wait_for("documentele nu pornesc", &|| top_named("documente").is_some());
    sched::sleep_ms(500);
    push_key(Key::End);
    for c in " (OS)".chars() {
        push_key(Key::Char(c));
        sched::sleep_ms(60);
    }
    // Two lines down is the table of contents, a fixed block: the letter is refused.
    push_key(Key::Down);
    push_key(Key::Down);
    push_key(Key::Char('x'));
    sched::sleep_ms(300);
    push_key(Key::Ctrl('s'));
    let saved = || String::from_utf8(fs::read_all(work).unwrap_or_default()).unwrap_or_default();
    wait_for("Ctrl+S nu salveaza", &|| saved().contains("Raport de probă (OS)"));
    assert!(!saved().contains("x[cuprins]") && !saved().contains("[cuprins]"), "test documente-suita: blocul fix s-a schimbat");
    let c = run(&["documente", "--compara", "/disk/suita/bogat.sdoc", work]);
    assert!(c == 1, "test documente-suita: compara -> {}", c);
    serial_println!("test: documente-suita: dupa editare doar titlul difera");
    serial_println!("DOCUMENTE-SUITA: captura");
    sched::sleep_ms(1500); // the harness saves the screen now
    push_key(Key::Escape);
    assert!(proc::wait(d) == 0, "test documente-suita: Esc nu inchide un document salvat");
    assert!(run(&["documente", "--verifica", work]) == 0, "test documente-suita: documentul salvat nu se reciteste la fel");
    serial_println!("test: documente-suita OK");
}

/// P6-TUF-123 (laborator L1 p. 3), scenario `documente-word`: the five Word models of K.G.B. stay the same after a save
/// (every part of the package), two broken files are refused and left as they were, a paragraph edited in the window
/// changes only that block of word/document.xml, and the saved file reads back the same.
#[cfg(feature = "test-documente-word")]
fn test_documents_word() {
    use drivers::keyboard::{Key, push_key};
    let wait_for = |what: &str, ok: &dyn Fn() -> bool| {
        let deadline = arch::x86_64::apic::ticks() + 10 * arch::x86_64::apic::HZ;
        while !ok() {
            assert!(arch::x86_64::apic::ticks() < deadline, "test documente-word: {}", what);
            sched::sleep_ms(50);
        }
    };
    let top_named = |name: &str| -> Option<u64> {
        let (owner, _) = ui::top_window()?;
        proc::list().into_iter().find(|(id, n)| *id == owner && n == name).map(|(id, _)| id)
    };
    let run = |args: &[&str]| -> i64 {
        let app = proc::spawn_path("/bin/documente", args).expect("test: /bin/documente");
        proc::wait(app)
    };
    let good = ["/disk/word/administrativ-cerere.docx", "/disk/word/comercial-contract-servicii.docx",
        "/disk/word/comercial-oferta.docx", "/disk/word/hr-adeverinta-salariat.docx", "/disk/word/tehnic-pv-receptie.docx"];
    let mut args = alloc::vec!["documente", "--verifica"];
    args.extend(good);
    assert!(run(&args) == 0, "test documente-word: un document se schimba la salvare");
    serial_println!("test: documente-word: {} documente Word la fel dupa salvare", good.len());
    for bad in ["/disk/word/refuzat-nu-e-zip.docx", "/disk/word/refuzat-fara-document.docx"] {
        assert!(run(&["documente", "--verifica", bad]) == 2, "test documente-word: {} nu e refuzat", bad);
        let before = fs::read_all(bad).unwrap_or_default();
        assert!(run(&["documente", bad]) == 2, "test documente-word: fereastra deschide {}", bad);
        assert!(fs::read_all(bad).unwrap_or_default() == before, "test documente-word: {} scris peste", bad);
    }
    serial_println!("test: documente-word: cele 2 fisiere gresite refuzate, nescrise");
    let work = "/disk/word/lucru.docx";
    let original = fs::read_all(good[3]).expect("test: adeverinta");
    let _ = fs::remove(work);
    fs::create(work, fs::Kind::File).expect("test documente-word: lucru.docx");
    fs::write(work, 0, &original).expect("test documente-word: scriere");
    let d = proc::spawn_path("/bin/documente", &["documente", work]).expect("test: /bin/documente");
    wait_for("documentele nu pornesc", &|| top_named("documente").is_some());
    sched::sleep_ms(500);
    push_key(Key::End);
    for c in " (OS)".chars() {
        push_key(Key::Char(c));
        sched::sleep_ms(60);
    }
    sched::sleep_ms(300);
    push_key(Key::Ctrl('s'));
    wait_for("Ctrl+S nu salveaza", &|| fs::read_all(work).unwrap_or_default() != original);
    sched::sleep_ms(300);
    let c = run(&["documente", "--compara", good[3], work]);
    assert!(c == 1, "test documente-word: compara -> {}", c);
    serial_println!("test: documente-word: dupa editare doar primul paragraf difera");
    serial_println!("DOCUMENTE-WORD: captura");
    sched::sleep_ms(1500); // the harness saves the screen now
    push_key(Key::Escape);
    assert!(proc::wait(d) == 0, "test documente-word: Esc nu inchide un document salvat");
    assert!(run(&["documente", "--verifica", work]) == 0, "test documente-word: documentul salvat nu se reciteste la fel");
    serial_println!("test: documente-word OK");
}

/// P6-TUF-53 (coada #51), scenario `documente`: a new document typed with the keys: a title (Ctrl+T), a text paragraph
/// with bold words (Ctrl+B), a bulleted list of two items ended by Enter on an empty item, a last paragraph with
/// diacritics. Ctrl+S writes the expected Markdown, Ctrl+E the expected text (screenshot); opened again it has 5
/// paragraphs, the "Text" button changes the title, Esc asks once before closing without saving.
#[cfg(feature = "test-documente")]
fn test_documents() {
    use alloc::string::String;
    use drivers::keyboard::{Key, push_key};
    use input::{MouseEvent, push_mouse};
    let wait_for = |what: &str, ok: &dyn Fn() -> bool| {
        let deadline = arch::x86_64::apic::ticks() + 10 * arch::x86_64::apic::HZ;
        while !ok() {
            assert!(arch::x86_64::apic::ticks() < deadline, "test documente: {}", what);
            sched::sleep_ms(50);
        }
    };
    let top_named = |name: &str| -> Option<u64> {
        let (owner, _) = ui::top_window()?;
        proc::list().into_iter().find(|(id, n)| *id == owner && n == name).map(|(id, _)| id)
    };
    let typed = |s: &str| {
        for c in s.chars() {
            push_key(match c {
                '\n' => Key::Enter,
                c => Key::Char(c),
            });
            sched::sleep_ms(60);
        }
        sched::sleep_ms(300);
    };
    let ctrl = |c: char| {
        push_key(Key::Ctrl(c));
        sched::sleep_ms(300);
    };
    let text = |p: &str| String::from_utf8(fs::read_all(p).unwrap_or_default()).unwrap_or_default();
    let d = proc::spawn_path("/bin/documente", &["documente", "/disk/doc.md"]).expect("test: /bin/documente");
    wait_for("documentele nu pornesc", &|| top_named("documente").is_some());
    sched::sleep_ms(500);
    ctrl('t');
    typed("Raport lunar\nTotul a mers ");
    ctrl('b');
    typed("foarte bine");
    ctrl('b');
    typed(".\n");
    ctrl('t');
    ctrl('t');
    ctrl('t');
    typed("mere\npere\n\nGata, în ordine.");
    ctrl('s');
    wait_for("Ctrl+S nu salveaza", &|| fs::read_all("/disk/doc.md").is_ok());
    let md = text("/disk/doc.md");
    let want = "# Raport lunar\n\nTotul a mers **foarte bine**.\n\n- mere\n- pere\n\nGata, în ordine.\n";
    assert!(md == want, "test documente: markdown: {:?}", md);
    ctrl('e');
    wait_for("Ctrl+E nu exporta", &|| fs::read_all("/disk/doc.txt").is_ok());
    let txt = text("/disk/doc.txt");
    let want = "Raport lunar\n============\n\nTotul a mers foarte bine.\n\n- mere\n- pere\n\nGata, în ordine.\n";
    assert!(txt == want, "test documente: text: {:?}", txt);
    serial_println!("test: documente: markdown si textul exportat sunt cei asteptati");
    serial_println!("DOCUMENTE: captura");
    sched::sleep_ms(1500); // the harness saves the screen now
    push_key(Key::Escape);
    assert!(proc::wait(d) == 0, "test documente: Esc nu inchide un document salvat");
    let d = proc::spawn_path("/bin/documente", &["documente", "/disk/doc.md"]).expect("test: /bin/documente");
    wait_for("documentul nu se redeschide", &|| top_named("documente").is_some());
    sched::sleep_ms(500);
    let (_, (sx, sy)) = ui::top_window().expect("test: fara fereastra");
    let (cx, cy) = ui::cursor().expect("test: serverul grafic nu merge");
    // The "Text" button: x 168..220 of the bar.
    let (x, y) = (sx + 194, sy + 18);
    push_mouse(MouseEvent { dx: (x as isize - cx as isize) as i16, dy: (y as isize - cy as isize) as i16, buttons: 0 });
    push_mouse(MouseEvent { dx: 0, dy: 0, buttons: 1 });
    push_mouse(MouseEvent { dx: 0, dy: 0, buttons: 0 });
    sched::sleep_ms(500);
    push_key(Key::Escape);
    sched::sleep_ms(400);
    assert!(proc::list().iter().any(|(i, _)| *i == d), "test documente: Esc a inchis fara sa intrebe");
    push_key(Key::Escape);
    assert!(proc::wait(d) == 0, "test documente: al doilea Esc nu inchide");
    assert!(text("/disk/doc.md") == md, "test documente: fisierul s-a schimbat fara salvare");
    serial_println!("test: documente OK");
}

/// P6-TUF-51 (coada #49), scenario `navigator`: the window browser on the test site (tools/web-test-server.py,
/// `/navigator`): the page with its heading, links, form and the PNG inside a link (screenshot); Tab + Enter opens the
/// first link, Backspace comes back; the zip is downloaded to /disk/primite (bytes checked, noted as from the
/// internet, the page stays); the search field filled and sent (GET /cauta?q=...); a bookmark shows on the home page;
/// a host whose certificate does not match gets the warning page.
#[cfg(feature = "test-navigator")]
fn test_navigator() {
    use alloc::string::String;
    use drivers::keyboard::{Key, push_key};
    use input::{MouseEvent, push_mouse};
    assert!(net::wait_ready(5000), "test: DHCP nu a dat nicio adresa");
    add_test_root();
    let wait_for = |what: &str, ok: &dyn Fn() -> bool| {
        let deadline = arch::x86_64::apic::ticks() + 20 * arch::x86_64::apic::HZ;
        while !ok() {
            assert!(arch::x86_64::apic::ticks() < deadline, "test navigator: {}", what);
            sched::sleep_ms(50);
        }
    };
    let top_named = |name: &str| -> Option<u64> {
        let (owner, _) = ui::top_window()?;
        proc::list().into_iter().find(|(id, n)| *id == owner && n == name).map(|(id, _)| id)
    };
    let key = |k: Key, ms: u64| {
        push_key(k);
        sched::sleep_ms(ms);
    };
    let tabs = |n: usize| {
        for _ in 0..n {
            push_key(Key::Tab);
            sched::sleep_ms(250);
        }
    };
    let site = "https://test.cyber.local:18447/navigator";
    let nav = proc::spawn_path("/bin/navigator", &["navigator", site, "--adresa", "10.0.2.2"]).expect("test: /bin/navigator");
    wait_for("navigatorul nu porneste", &|| top_named("navigator").is_some());
    sched::sleep_ms(4000); // the page, then its picture
    serial_println!("NAVIGATOR: captura");
    sched::sleep_ms(1500); // the harness saves the screen now
    // Tab 1 = the link to the documentation.
    tabs(1);
    key(Key::Enter, 3000);
    key(Key::Backspace, 3000);
    // Tab 2 = the zip: downloaded, the page stays.
    tabs(2);
    key(Key::Enter, 3000);
    let zip = fs::read_all("/disk/primite/fisier.zip").expect("test navigator: fisierul descarcat lipseste");
    assert!(zip.len() == 4 + 1024 && zip.starts_with(b"PK\x03\x04") && zip[4..].iter().enumerate().all(|(i, &b)| b == (i % 256) as u8), "test navigator: fisierul descarcat difera ({} octeti)", zip.len());
    let note = String::from_utf8(fs::read_all("/disk/primite/.de-pe-internet.txt").unwrap_or_default()).unwrap_or_default();
    assert!(note.starts_with("fisier.zip\thttps://test.cyber.local:18447/fisier.zip"), "test navigator: nota descarcarii: {:?}", note);
    serial_println!("test: navigator: fisier.zip descarcat ({} octeti), notat ca venit de pe internet", zip.len());
    // The same link again (still chosen): a second copy, never over the first.
    key(Key::Enter, 3000);
    let again = fs::read_all("/disk/primite/fisier-2.zip").expect("test navigator: a doua descarcare lipseste");
    assert!(again == zip, "test navigator: a doua descarcare difera");
    serial_println!("test: navigator: a doua descarcare -> fisier-2.zip");
    // Tab 4 = the search field (after the picture's link): Enter, write, Enter sends the form.
    tabs(2);
    key(Key::Enter, 400);
    for c in "mere".chars() {
        key(Key::Char(c), 120);
    }
    key(Key::Enter, 3000);
    key(Key::Backspace, 3000);
    key(Key::Ctrl('d'), 500);
    // The "Acasa" button: x 144..192 of the bar.
    let (_, (sx, sy)) = ui::top_window().expect("test: fara fereastra");
    let (cx, cy) = ui::cursor().expect("test: serverul grafic nu merge");
    let (x, y) = (sx + 168, sy + 20);
    push_mouse(MouseEvent { dx: (x as isize - cx as isize) as i16, dy: (y as isize - cy as isize) as i16, buttons: 0 });
    push_mouse(MouseEvent { dx: 0, dy: 0, buttons: 1 });
    push_mouse(MouseEvent { dx: 0, dy: 0, buttons: 0 });
    sched::sleep_ms(1000);
    key(Key::Escape, 300);
    assert!(proc::wait(nav) == 0, "test navigator: Esc nu inchide");
    // A certificate for another name: the warning page, nothing else.
    let bad = proc::spawn_path("/bin/navigator", &["navigator", "https://alt.example:18447/", "--adresa", "10.0.2.2"]).expect("test: /bin/navigator");
    wait_for("navigatorul nu porneste", &|| top_named("navigator").is_some());
    sched::sleep_ms(4000);
    proc::kill(bad);
    proc::wait(bad);
    serial_println!("test: navigator OK");
}

/// P6-TUF-90 (coada #95), scenario `navigator-stil`: the browser v2 on the test page /stil2 (colours, backgrounds, a
/// centred block, white text on white, a table in columns, a nested table cell by cell, a picture): the screenshot,
/// then the tabs: Ctrl+T opens the home page in a second tab, Ctrl+K / Ctrl+J move between them, Ctrl+W closes one
/// and the first tab comes back with its page (and its picture loaded again).
#[cfg(feature = "test-navigator-stil")]
fn test_navigator_style() {
    use drivers::keyboard::{Key, push_key};
    assert!(net::wait_ready(5000), "test: DHCP nu a dat nicio adresa");
    add_test_root();
    let deadline = arch::x86_64::apic::ticks() + 20 * arch::x86_64::apic::HZ;
    let key = |k: Key, ms: u64| {
        push_key(k);
        sched::sleep_ms(ms);
    };
    let site = "https://test.cyber.local:18447/stil2";
    let nav = proc::spawn_path("/bin/navigator", &["navigator", site, "--adresa", "10.0.2.2"]).expect("test: /bin/navigator");
    while ui::top_window().is_none_or(|(o, _)| o != nav) {
        assert!(arch::x86_64::apic::ticks() < deadline, "test navigator-stil: navigatorul nu porneste");
        sched::sleep_ms(50);
    }
    sched::sleep_ms(4000); // the page, then its picture
    serial_println!("NAVIGATOR-STIL: captura");
    sched::sleep_ms(1500); // the harness saves the screen now
    key(Key::Ctrl('t'), 1500);
    key(Key::Ctrl('k'), 2500);
    key(Key::Ctrl('j'), 1500);
    key(Key::Ctrl('w'), 2500);
    key(Key::Ctrl('w'), 800); // the last tab is never closed
    key(Key::Escape, 300);
    assert!(proc::wait(nav) == 0, "test navigator-stil: Esc nu inchide");
    serial_println!("test: navigator-stil OK");
}

/// P6-TUF-92 (coada #95, N1), scenario `navigator-n1`: the browser on our own engine, page /n1 (a linked stylesheet,
/// a float, a complex table, lists, font sizes, a picture with its size): the screenshot, then a mouse click on the
/// link the page puts at a known place (`position: absolute; left: 600px; top: 420px`): the hit test on the laid-out
/// boxes must find it and open its page; Backspace comes back, Esc closes.
#[cfg(feature = "test-navigator-n1")]
fn test_navigator_n1() {
    use drivers::keyboard::{Key, push_key};
    use input::{MouseEvent, push_mouse};
    assert!(net::wait_ready(5000), "test: DHCP nu a dat nicio adresa");
    add_test_root();
    let deadline = arch::x86_64::apic::ticks() + 20 * arch::x86_64::apic::HZ;
    let site = "https://test.cyber.local:18447/n1";
    let nav = proc::spawn_path("/bin/navigator", &["navigator", site, "--adresa", "10.0.2.2"]).expect("test: /bin/navigator");
    while ui::top_window().is_none_or(|(o, _)| o != nav) {
        assert!(arch::x86_64::apic::ticks() < deadline, "test navigator-n1: navigatorul nu porneste");
        sched::sleep_ms(50);
    }
    sched::sleep_ms(8000); // the page, its stylesheet, then its four pictures
    serial_println!("NAVIGATOR-N1: captura");
    sched::sleep_ms(1500); // the harness saves the screen now
    // The link: page (600, 420) + its padding; the page starts 70 px below the window's top.
    let (_, (sx, sy)) = ui::top_window().expect("test: fara fereastra");
    let (cx, cy) = ui::cursor().expect("test: serverul grafic nu merge");
    let (x, y) = (sx + 620, sy + 70 + 432);
    push_mouse(MouseEvent { dx: (x as isize - cx as isize) as i16, dy: (y as isize - cy as isize) as i16, buttons: 0 });
    push_mouse(MouseEvent { dx: 0, dy: 0, buttons: 1 });
    push_mouse(MouseEvent { dx: 0, dy: 0, buttons: 0 });
    sched::sleep_ms(3000);
    push_key(Key::Backspace);
    sched::sleep_ms(3000);
    push_key(Key::Escape);
    sched::sleep_ms(300);
    assert!(proc::wait(nav) == 0, "test navigator-n1: Esc nu inchide");
    serial_println!("test: navigator-n1 OK");
}

/// P6-TUF-93 (coada #95, N2), scenario `navigator-n2`: page /n2 laid out with flexbox (a header row, a sidebar
/// beside a growing column, wrapping cards); the screenshot, then a click on the link that only flex alignment puts at
/// a known place (a 720 x 400 container, justify-content: flex-end, align-items: center: the link at 620..720, 185..215).
#[cfg(feature = "test-navigator-n2")]
fn test_navigator_n2() {
    use drivers::keyboard::{Key, push_key};
    use input::{MouseEvent, push_mouse};
    assert!(net::wait_ready(5000), "test: DHCP nu a dat nicio adresa");
    add_test_root();
    let deadline = arch::x86_64::apic::ticks() + 20 * arch::x86_64::apic::HZ;
    let nav = proc::spawn_path("/bin/navigator", &["navigator", "https://test.cyber.local:18447/n2", "--adresa", "10.0.2.2"]).expect("test: /bin/navigator");
    while ui::top_window().is_none_or(|(o, _)| o != nav) {
        assert!(arch::x86_64::apic::ticks() < deadline, "test navigator-n2: navigatorul nu porneste");
        sched::sleep_ms(50);
    }
    sched::sleep_ms(5000);
    serial_println!("NAVIGATOR-N2: captura");
    sched::sleep_ms(1500); // the harness saves the screen now
    // The page starts 70 px below the window's top.
    let (_, (sx, sy)) = ui::top_window().expect("test: fara fereastra");
    let (cx, cy) = ui::cursor().expect("test: serverul grafic nu merge");
    let (x, y) = (sx + 670, sy + 70 + 200);
    push_mouse(MouseEvent { dx: (x as isize - cx as isize) as i16, dy: (y as isize - cy as isize) as i16, buttons: 0 });
    push_mouse(MouseEvent { dx: 0, dy: 0, buttons: 1 });
    push_mouse(MouseEvent { dx: 0, dy: 0, buttons: 0 });
    sched::sleep_ms(3000);
    push_key(Key::Backspace);
    sched::sleep_ms(3000);
    push_key(Key::Escape);
    sched::sleep_ms(300);
    assert!(proc::wait(nav) == 0, "test navigator-n2: Esc nu inchide");
    serial_println!("test: navigator-n2 OK");
}

/// P6-TUF-90 (coada #95), scenario `navigator-public` (needs the internet, CYBER_NET=1): three simple public sites
/// through verified HTTPS, each in its own tab (Ctrl+T, Ctrl+L, the address, Enter); the scenario checks their titles.
#[cfg(feature = "test-navigator-public")]
fn test_navigator_public() {
    use drivers::keyboard::{Key, push_key};
    assert!(net::wait_ready(5000), "test: DHCP nu a dat nicio adresa");
    let key = |k: Key, ms: u64| {
        push_key(k);
        sched::sleep_ms(ms);
    };
    let nav = proc::spawn_path("/bin/navigator", &["navigator", "https://example.com/"]).expect("test: /bin/navigator");
    let deadline = arch::x86_64::apic::ticks() + 20 * arch::x86_64::apic::HZ;
    while ui::top_window().is_none_or(|(o, _)| o != nav) {
        assert!(arch::x86_64::apic::ticks() < deadline, "test navigator-public: navigatorul nu porneste");
        sched::sleep_ms(50);
    }
    sched::sleep_ms(8000);
    // P6-TUF-92 step 7, the usual pages: documentation, a blog and a long Wikipedia article (each in its own tab).
    for url in ["https://docs.python.org/3/tutorial/introduction.html", "https://blog.rust-lang.org/", "https://ro.wikipedia.org/wiki/Cluj-Napoca"] {
        key(Key::Ctrl('t'), 1500);
        key(Key::Ctrl('l'), 300);
        for c in url.chars() {
            key(Key::Char(c), 40);
        }
        // Every stylesheet and picture is its own HTTPS connection: give each page time. P6-395: 90 s was too short
        // on a slow GitHub machine (CI 621: the blog's title came after the screenshot line), so 150 s.
        key(Key::Enter, 150000);
    }
    serial_println!("NAVIGATOR-PUBLIC: captura");
    sched::sleep_ms(1500);
    key(Key::Escape, 300);
    assert!(proc::wait(nav) == 0, "test navigator-public: Esc nu inchide");
    serial_println!("test: navigator-public OK");
}

/// P6-TUF-57 (coada #55), scenario `prezentare`: the slideshow over the whole screen (no frame, at 0,0) on the four test
/// pictures: by itself after 2 s, Space pauses and goes on, the arrows / Home / End move, + makes it longer, Esc ends.
#[cfg(feature = "test-prezentare")]
fn test_slideshow() {
    use drivers::keyboard::{Key, push_key};
    let wait_for = |what: &str, secs: u64, ok: &dyn Fn() -> bool| {
        let deadline = arch::x86_64::apic::ticks() + secs * arch::x86_64::apic::HZ;
        while !ok() {
            assert!(arch::x86_64::apic::ticks() < deadline, "test prezentare: {}", what);
            sched::sleep_ms(50);
        }
    };
    let key = |k: Key, ms: u64| {
        push_key(k);
        sched::sleep_ms(ms);
    };
    let app = proc::spawn_path("/bin/prezentare", &["prezentare", "/disk/poze", "--secunde", "2"]).expect("test: /bin/prezentare");
    wait_for("ecranul nu apare", 10, &|| ui::top_window().is_some_and(|(o, _)| o == app));
    assert!(ui::window_of(app) == Some((0, 0)), "test prezentare: nu e pe tot ecranul: {:?}", ui::window_of(app));
    serial_println!("test: prezentare: pe tot ecranul, fara rama");
    sched::sleep_ms(2600); // the second picture by itself
    serial_println!("PREZENTARE: captura");
    sched::sleep_ms(800);
    key(Key::Char(' '), 3000); // paused: nothing moves
    key(Key::Char(' '), 300);
    key(Key::Right, 500);
    key(Key::Home, 500);
    key(Key::End, 500);
    key(Key::Left, 500);
    key(Key::Char('+'), 300);
    key(Key::Escape, 0);
    assert!(proc::wait(app) == 0, "test prezentare: nu s-a inchis cu Esc");
    serial_println!("test: prezentare OK");
}

/// P6-TUF-96 (row 7 of the TUF lab queue, 5.3), scenario `diapozitive`: a .pptx made on the host (tools/pptx-proba.py)
/// read by /bin/diapozitive: `info` and `text` (titles, list levels, numbering, table, notes, the hidden slide), each
/// slide drawn into a PNG (tools/after-diapozitive.sh checks their pixels from Linux), a PNG never written over, then the
/// show: over the whole screen, the hidden slide skipped, the notes, first / last, Esc.
#[cfg(feature = "test-diapozitive")]
fn test_slides_pptx() {
    use drivers::keyboard::{Key, push_key};
    let f = "/disk/prezentari/proba.pptx";
    let run = |args: &[&str]| -> i64 {
        let app = proc::spawn_path("/bin/diapozitive", args).expect("test: /bin/diapozitive");
        proc::wait(app)
    };
    assert!(run(&["diapozitive", "info", f]) == 0, "test diapozitive: info");
    assert!(run(&["diapozitive", "text", f]) == 0, "test diapozitive: text");
    assert!(run(&["diapozitive", "text", f, "9"]) == 1, "test diapozitive: a 9-a diapozitiva");
    serial_println!("test: diapozitive: info si text OK");
    let _ = fs::create("/disk/diapozitive", fs::Kind::Dir);
    for n in 1..=5 {
        let (num, out) = (alloc::format!("{}", n), alloc::format!("/disk/diapozitive/d{}.png", n));
        assert!(run(&["diapozitive", "poza", f, &num, &out]) == 0, "test diapozitive: poza {}", n);
    }
    assert!(run(&["diapozitive", "poza", f, "2", "/disk/diapozitive/d1.png"]) == 1, "test diapozitive: a scris peste d1.png");
    assert!(run(&["diapozitive", "poza", "/disk/prezentari/nu-e.pptx", "1", "/disk/diapozitive/x.png"]) == 1, "test diapozitive: fisier lipsa");
    serial_println!("test: diapozitive: 5 diapozitive desenate in PNG, niciuna scrisa peste alta");

    let wait_for = |what: &str, secs: u64, ok: &dyn Fn() -> bool| {
        let deadline = arch::x86_64::apic::ticks() + secs * arch::x86_64::apic::HZ;
        while !ok() {
            assert!(arch::x86_64::apic::ticks() < deadline, "test diapozitive: {}", what);
            sched::sleep_ms(50);
        }
    };
    let key = |k: Key, ms: u64| {
        push_key(k);
        sched::sleep_ms(ms);
    };
    let app = proc::spawn_path("/bin/diapozitive", &["diapozitive", f]).expect("test: /bin/diapozitive");
    wait_for("ecranul nu apare", 15, &|| ui::top_window().is_some_and(|(o, _)| o == app));
    assert!(ui::window_of(app) == Some((0, 0)), "test diapozitive: nu e pe tot ecranul: {:?}", ui::window_of(app));
    serial_println!("test: diapozitive: pe tot ecranul");
    key(Key::Right, 600);
    key(Key::Right, 1500);
    serial_println!("DIAPOZITIVE: captura");
    sched::sleep_ms(800);
    key(Key::Char('o'), 400);
    key(Key::End, 400); // 4/4: the hidden fifth is skipped
    key(Key::Right, 400); // stays on the last
    key(Key::Home, 400);
    key(Key::Left, 400); // stays on the first
    key(Key::Escape, 0);
    assert!(proc::wait(app) == 0, "test diapozitive: nu s-a inchis cu Esc");
    serial_println!("test: diapozitive OK");
}

/// P6-TUF-97 (row 10 of the TUF lab queue, 5.6), scenario `email`: /bin/email against the test mail server
/// (tools/email-test-server.py: IMAP 10.0.2.2:18453 and SMTP 10.0.2.2:18454, both TLS 1.3 with the test certificate;
/// an invented account). The list, a UTF-8 message with an HTML alternative, the attachments saved (and refused the
/// second time), a message sent with an attachment and read back over IMAP, the whole message saved as .eml and read
/// from the disk; then a wrong password and a missing account. tools/after-email.sh checks the files on the disk.
#[cfg(feature = "test-email")]
fn test_email() {
    assert!(net::wait_ready(5000), "test: DHCP nu a dat nicio adresa");
    add_test_root();
    let put = |path: &str, data: &[u8]| {
        let _ = fs::remove(path);
        fs::create(path, fs::Kind::File).expect("test email: fisier");
        fs::write(path, 0, data).expect("test email: scriere");
    };
    put(
        "/etc/email.conf",
        b"# test: the test mail server (an invented account)\nimap = test.cyber.local\nimap_port = 18453\n\
smtp = test.cyber.local\nsmtp_port = 18454\nutilizator = proba@cyber.local\nnume = Proba Cyber\nadresa = 10.0.2.2\n\
parola = /etc/email.parola\n",
    );
    put("/etc/email.parola", b"parola-de-proba\n");
    let run = |args: &[&str]| -> i64 {
        let app = proc::spawn_path("/bin/email", args).expect("test: /bin/email");
        let code = proc::wait(app);
        serial_println!("test: email {} -> {}", args[1..].join(" "), code);
        code
    };
    // P6-513: only `email` sees the password's file; another program is told it does not exist.
    let cat = proc::spawn_path("/bin/cat", &["cat", "/etc/email.parola"]).expect("test: /bin/cat");
    assert!(proc::wait(cat) != 0, "test email: alt program citeste parola");
    serial_println!("test: email: parola ascunsa de celelalte programe");
    let png = "/disk/primite/poză factură.png";
    assert!(run(&["email", "cont"]) == 0, "test email: cont");
    assert!(run(&["email", "lista"]) == 0, "test email: lista");
    assert!(run(&["email", "citeste", "2"]) == 0, "test email: citeste 2");
    assert!(run(&["email", "citeste", "9"]) == 1, "test email: scrisoarea 9 nu exista");
    assert!(run(&["email", "atasamente", "3", "/disk/primite"]) == 0, "test email: atasamentele");
    assert!(run(&["email", "atasamente", "3", "/disk/primite"]) == 1, "test email: a scris peste atasament");
    assert!(
        run(&["email", "trimite", "Ana Pop <ana@exemplu.ro>", "Poză din OS — ședință", "/disk/email/scrisoare.txt", png]) == 0,
        "test email: trimite"
    );
    assert!(run(&["email", "lista", "2"]) == 0, "test email: lista dupa trimitere");
    assert!(run(&["email", "citeste", "4"]) == 0, "test email: citeste 4");
    assert!(run(&["email", "atasamente", "4", "/disk/inapoi"]) == 0, "test email: atasamentul trimis, primit inapoi");
    assert!(run(&["email", "salveaza", "4", "/disk/email/4.eml"]) == 0, "test email: salveaza");
    assert!(run(&["email", "citeste", "/disk/email/4.eml"]) == 0, "test email: .eml de pe disc");
    serial_println!("test: email: citit, salvat, trimis si primit inapoi");
    assert!(run(&["email", "trimite", "nu-e-adresa", "x", "/disk/email/scrisoare.txt"]) == 1, "test email: adresa gresita");
    put("/etc/email.parola", b"parola-gresita\n");
    assert!(run(&["email", "lista"]) == 1, "test email: parola gresita primita");
    assert!(run(&["email", "trimite", "ana@exemplu.ro", "x", "/disk/email/scrisoare.txt"]) == 1, "test email: SMTP fara parola buna");
    let _ = fs::remove("/etc/email.conf");
    assert!(run(&["email", "lista"]) == 1, "test email: fara cont");
    serial_println!("test: email OK");
}

/// P6-TUF-98, scenario `email-fereastra`: the e-mail window against the test server: the list, the newest message
/// opened, its attachment saved (Ctrl+S), an answer written and sent (Ctrl+R, Ctrl+T), the list reloaded with it, a
/// new message with an attachment typed in the fields (Ctrl+N), both saved as .eml (Ctrl+E) for tools/after-email-fereastra.sh,
/// a draft kept when giving up (Esc twice); then a saved .eml opened without an account, and the window without one.
#[cfg(feature = "test-email-fereastra")]
fn test_email_window() {
    use drivers::keyboard::{Key, push_key};
    assert!(net::wait_ready(5000), "test: DHCP nu a dat nicio adresa");
    add_test_root();
    let put = |path: &str, data: &[u8]| {
        let _ = fs::remove(path);
        fs::create(path, fs::Kind::File).expect("test email: fisier");
        fs::write(path, 0, data).expect("test email: scriere");
    };
    put(
        "/etc/email.conf",
        b"# test: the test mail server (an invented account)\nimap = test.cyber.local\nimap_port = 18453\n\
smtp = test.cyber.local\nsmtp_port = 18454\nutilizator = proba@cyber.local\nnume = Proba Cyber\nadresa = 10.0.2.2\n\
parola = /etc/email.parola\n",
    );
    put("/etc/email.parola", b"parola-de-proba\n");
    let key = |k: Key, ms: u64| {
        push_key(k);
        sched::sleep_ms(ms);
    };
    let typ = |t: &str| {
        for ch in t.chars() {
            key(
                match ch {
                    '\n' => Key::Enter,
                    '\t' => Key::Tab,
                    c => Key::Char(c),
                },
                20,
            );
        }
    };
    let wait_file = |p: &str, what: &str| {
        let deadline = arch::x86_64::apic::ticks() + 40 * arch::x86_64::apic::HZ;
        while fs::kind(p).is_err() {
            assert!(arch::x86_64::apic::ticks() < deadline, "test email-fereastra: {} ({} lipseste)", what, p);
            sched::sleep_ms(100);
        }
        sched::sleep_ms(300);
    };
    let start = |args: &[&str]| {
        let app = proc::spawn_path("/bin/email", args).expect("test: /bin/email");
        let deadline = arch::x86_64::apic::ticks() + 10 * arch::x86_64::apic::HZ;
        while !ui::top_window().is_some_and(|(o, _)| o == app) {
            assert!(arch::x86_64::apic::ticks() < deadline, "test email-fereastra: fereastra nu apare");
            sched::sleep_ms(50);
        }
        sched::sleep_ms(300);
        app
    };
    let png = "/disk/primite/poz\u{103} factur\u{103}.png";
    let app = start(&["email"]);
    // The keys wait in the window's queue while it talks to the server.
    key(Key::Enter, 100); // the newest: 3, with the picture
    key(Key::Ctrl('s'), 100);
    wait_file(png, "atasamentul nu s-a salvat");
    let want: alloc::vec::Vec<u8> = (0..3000u32).map(|i| ((i * 7 + 3) % 256) as u8).collect();
    assert!(fs::read_all(png).unwrap_or_default() == want, "test email-fereastra: atasamentul are alti octeti");
    serial_println!("test: email-fereastra: scrisoarea 3 deschisa, atasamentul salvat");
    serial_println!("EMAIL: captura");
    sched::sleep_ms(1500); // the harness saves the screen now
    key(Key::Ctrl('r'), 300);
    typ("Mul\u{21b}umesc, am primit factura.");
    key(Key::Ctrl('t'), 100); // sent, then the list again, with the answer on top
    key(Key::Enter, 100);
    key(Key::Ctrl('e'), 100);
    wait_file("/disk/email/scrisoare-4.eml", "raspunsul nu a ajuns in lista");
    key(Key::Escape, 200);
    key(Key::Ctrl('n'), 200);
    typ("Ana Pop <ana@exemplu.ro>\tProb\u{103} nou\u{103}\t");
    typ(png);
    typ("\tSalut!\n.punct la inceput de rand\nA treia linie\n");
    key(Key::Ctrl('t'), 100);
    key(Key::Enter, 100);
    key(Key::Ctrl('e'), 100);
    wait_file("/disk/email/scrisoare-5.eml", "scrisoarea noua nu a ajuns in lista");
    key(Key::Escape, 200);
    key(Key::Ctrl('n'), 200);
    typ("ciorna@exemplu.ro");
    key(Key::Escape, 200);
    key(Key::Escape, 200);
    wait_file("/disk/email/ciorne/ciorna-001.txt", "ciorna nu s-a pastrat");
    let draft = fs::read_all("/disk/email/ciorne/ciorna-001.txt").unwrap_or_default();
    assert!(draft == b"Catre: ciorna@exemplu.ro\nSubiect: \nAtasamente: \n\n\n", "test email-fereastra: ciorna {:?}", core::str::from_utf8(&draft));
    key(Key::Escape, 200);
    assert!(proc::wait(app) == 0, "test email-fereastra: fereastra nu iese cu 0");
    serial_println!("test: email-fereastra: raspuns, scrisoare noua si ciorna");
    let _ = fs::remove("/etc/email.conf");
    let app = start(&["email", "/disk/email/scrisoare-5.eml"]);
    key(Key::Ctrl('r'), 300); // an answer needs the account: refused in the window
    key(Key::Ctrl('t'), 300);
    key(Key::Escape, 200);
    key(Key::Escape, 200);
    key(Key::Escape, 200);
    assert!(proc::wait(app) == 0, "test email-fereastra: fisierul .eml");
    let app = start(&["email"]);
    key(Key::Escape, 200);
    assert!(proc::wait(app) == 0, "test email-fereastra: fara cont");
    fs::flush("/disk").expect("test: golirea discului");
    serial_println!("test: email-fereastra OK");
}

/// P6-TUF-99, scenario `email-dosare`: folders and search against the test server: from the terminal (`dosare`, `cauta`
/// with diacritics, `dosar <nume> ...` in `Arhivă`, a folder that does not exist), then in the window: Ctrl+F finds one
/// message and opens it, Esc goes back to the whole list, Ctrl+D lists the folders, `Arhivă` opened, searched, and its
/// message saved as .eml (checked here: it is that folder's message).
#[cfg(feature = "test-email-dosare")]
fn test_email_folders() {
    use drivers::keyboard::{Key, push_key};
    assert!(net::wait_ready(5000), "test: DHCP nu a dat nicio adresa");
    add_test_root();
    let put = |path: &str, data: &[u8]| {
        let _ = fs::remove(path);
        fs::create(path, fs::Kind::File).expect("test email: fisier");
        fs::write(path, 0, data).expect("test email: scriere");
    };
    put(
        "/etc/email.conf",
        b"# test: the test mail server (an invented account)\nimap = test.cyber.local\nimap_port = 18453\n\
smtp = test.cyber.local\nsmtp_port = 18454\nutilizator = proba@cyber.local\nnume = Proba Cyber\nadresa = 10.0.2.2\n\
parola = /etc/email.parola\n",
    );
    put("/etc/email.parola", b"parola-de-proba\n");
    let run = |args: &[&str]| -> i64 {
        let app = proc::spawn_path("/bin/email", args).expect("test: /bin/email");
        let code = proc::wait(app);
        serial_println!("test: email {} -> {}", args[1..].join(" "), code);
        code
    };
    assert!(run(&["email", "dosare"]) == 0, "test email-dosare: dosare");
    assert!(run(&["email", "cauta", "\u{219}edin\u{21b}\u{103}"]) == 0, "test email-dosare: cauta");
    assert!(run(&["email", "cauta", "nu-exista-nicaieri"]) == 0, "test email-dosare: cauta fara rezultat");
    assert!(run(&["email", "dosar", "Arhiv\u{103}", "lista"]) == 0, "test email-dosare: dosar Arhiva lista");
    assert!(run(&["email", "dosar", "Arhiv\u{103}", "cauta", "plata"]) == 0, "test email-dosare: dosar Arhiva cauta");
    assert!(run(&["email", "dosar", "Arhiv\u{103}", "citeste", "1"]) == 0, "test email-dosare: dosar Arhiva citeste");
    assert!(run(&["email", "dosar", "Nu-exista", "lista"]) == 1, "test email-dosare: dosar care nu exista");
    // P6-514: the folders are listed even when the account's folder cannot be opened; and the account may name the
    // folder as the server writes it (modified UTF-7), the only form that worked before P6-TUF-99.
    assert!(run(&["email", "dosar", "Nu-exista", "dosare"]) == 0, "test email-dosare: dosarele fara dosarul curent");
    let conf = fs::read_all("/etc/email.conf").expect("test: email.conf");
    put("/etc/email.conf", &[&conf[..], b"dosar = Arhiv&AQM-\n"].concat());
    assert!(run(&["email", "lista"]) == 0, "test email-dosare: dosarul din cont, scris ca pe server");
    put("/etc/email.conf", &conf);
    serial_println!("test: email-dosare: din terminal OK");

    let key = |k: Key, ms: u64| {
        push_key(k);
        sched::sleep_ms(ms);
    };
    let typ = |t: &str| {
        for ch in t.chars() {
            key(if ch == '\n' { Key::Enter } else { Key::Char(ch) }, 20);
        }
    };
    let app = proc::spawn_path("/bin/email", &["email"]).expect("test: /bin/email");
    let deadline = arch::x86_64::apic::ticks() + 10 * arch::x86_64::apic::HZ;
    while !ui::top_window().is_some_and(|(o, _)| o == app) {
        assert!(arch::x86_64::apic::ticks() < deadline, "test email-dosare: fereastra nu apare");
        sched::sleep_ms(50);
    }
    sched::sleep_ms(300);
    // The keys wait in the window's queue while it talks to the server.
    key(Key::Ctrl('f'), 100);
    typ("\u{219}edin\u{21b}\u{103}\n");
    key(Key::Enter, 100); // the only one found: 2
    key(Key::Escape, 100); // back to the found list
    key(Key::Escape, 100); // the whole folder again
    key(Key::Ctrl('d'), 3000);
    // P6-514: down to the last folder (past the first screen); the server refuses to open it: no message of the old
    // list may stay (Enter opens nothing) and Ctrl+D still lists the folders.
    for _ in 0..17 {
        key(Key::Down, 20);
    }
    sched::sleep_ms(300);
    serial_println!("EMAIL: captura");
    sched::sleep_ms(1500); // the harness saves the screen now
    key(Key::Enter, 100);
    key(Key::Enter, 100);
    key(Key::Ctrl('d'), 3000);
    serial_println!("test: email-dosare: dupa dosarul care nu se deschide");
    key(Key::Home, 100);
    key(Key::Down, 100);
    key(Key::Enter, 300); // Arhivă
    key(Key::Ctrl('f'), 100);
    typ("plata\n");
    key(Key::Enter, 100);
    key(Key::Ctrl('e'), 100);
    let saved = "/disk/email/scrisoare-2.eml";
    let deadline = arch::x86_64::apic::ticks() + 40 * arch::x86_64::apic::HZ;
    while fs::kind(saved).is_err() {
        assert!(arch::x86_64::apic::ticks() < deadline, "test email-dosare: scrisoarea din Arhiva nu s-a salvat");
        sched::sleep_ms(100);
    }
    sched::sleep_ms(300);
    let raw = fs::read_all(saved).unwrap_or_default();
    let has = |needle: &[u8]| raw.windows(needle.len()).any(|w| w == needle);
    assert!(has(b"Subject: Plata facturii") && has(b"<a2@exemplu.ro>"), "test email-dosare: alta scrisoare salvata");
    key(Key::Escape, 200);
    key(Key::Escape, 200);
    key(Key::Escape, 200);
    assert!(proc::wait(app) == 0, "test email-dosare: fereastra nu iese cu 0");

    // P6-TUF-100: a sent message leaves a copy in the folder the server marks \Sent (APPEND); `trimise = nu` keeps
    // none; a folder that does not exist fails the copy but not the sending.
    put("/etc/scrisoare.txt", "Copia ramane \u{219}i la noi.\n".as_bytes());
    let send = || run(&["email", "trimite", "ana@exemplu.ro", "Copie de prob\u{103}", "/etc/scrisoare.txt"]);
    assert!(send() == 0, "test email-dosare: trimite cu copie");
    assert!(run(&["email", "dosar", "Trimise", "lista"]) == 0, "test email-dosare: Trimise dupa copie");
    put("/etc/email.conf", &[&conf[..], b"trimise = nu\n"].concat());
    assert!(send() == 0, "test email-dosare: trimite fara copie");
    put("/etc/email.conf", &[&conf[..], b"trimise = Nu-exista\n"].concat());
    assert!(send() == 0, "test email-dosare: copia refuzata nu opreste trimiterea");
    // P6-516: who keeps the copy, as `email cont` says it: the provider only when both servers are its own.
    let hosts = |smtp: &str| {
        let t = alloc::format!("imap = imap.gmail.com\nsmtp = {}\nutilizator = ana\nparola = /etc/email.parola\n", smtp);
        put("/etc/email.conf", t.as_bytes());
        assert!(run(&["email", "cont"]) == 0, "test email-dosare: cont");
    };
    hosts("smtp.gmail.com");
    hosts("mail.exemplu.ro");
    put("/etc/email.conf", &conf);
    assert!(run(&["email", "dosar", "Trimise", "lista"]) == 0, "test email-dosare: Trimise tot cu una");
    serial_println!("test: email-dosare: copia trimiselor OK");
    fs::flush("/disk").expect("test: golirea discului");
    serial_println!("test: email-dosare OK");
}

/// P6-TUF-101, scenario `email-noi`: the new mail. `email noi` notes INBOX the first time, then says what came (a
/// message sent to the account itself, which the test server puts in INBOX) and puts the notice on the desktop's
/// bar; a click on it opens the window, whose list takes the notice away; `email veghe` finds two more by itself, and
/// `email lista` takes that notice away too.
#[cfg(feature = "test-email-noi")]
fn test_email_new() {
    use drivers::keyboard::{Key, push_key};
    use input::{MouseEvent, push_mouse};
    assert!(net::wait_ready(5000), "test: DHCP nu a dat nicio adresa");
    add_test_root();
    let put = |path: &str, data: &[u8]| {
        let _ = fs::remove(path);
        fs::create(path, fs::Kind::File).expect("test email: fisier");
        fs::write(path, 0, data).expect("test email: scriere");
    };
    put(
        "/etc/email.conf",
        b"# test: the test mail server (an invented account)\nimap = test.cyber.local\nimap_port = 18453\n\
smtp = test.cyber.local\nsmtp_port = 18454\nutilizator = proba@cyber.local\nnume = Proba Cyber\nadresa = 10.0.2.2\n\
parola = /etc/email.parola\n",
    );
    put("/etc/email.parola", b"parola-de-proba\n");
    put("/etc/scrisoare.txt", b"O scrisoare pentru vestea de pe bara.\n");
    let run = |args: &[&str]| -> i64 {
        let app = proc::spawn_path("/bin/email", args).expect("test: /bin/email");
        let code = proc::wait(app);
        serial_println!("test: email {} -> {}", args[1..].join(" "), code);
        code
    };
    let notice = "/disk/email/veste.txt";
    let to_self = |subject: &str| run(&["email", "trimite", "proba@cyber.local", subject, "/etc/scrisoare.txt"]) == 0;
    assert!(run(&["email", "noi"]) == 0 && fs::kind(notice).is_err(), "test email-noi: prima verificare");
    assert!(run(&["email", "noi"]) == 0 && fs::kind(notice).is_err(), "test email-noi: nimic nou");
    assert!(to_self("Factura de iarna"), "test email-noi: trimite");
    assert!(run(&["email", "noi"]) == 0, "test email-noi: una noua");
    let text = fs::read_all(notice).unwrap_or_default();
    assert!(text.starts_with(b"scrisoare noua de la Proba Cyber: Factura de iarna\n"), "test email-noi: vestea {:?}", core::str::from_utf8(&text));
    assert!(run(&["email", "noi"]) == 0, "test email-noi: a doua oara nimic");
    // P6-517: one that came and was deleted elsewhere before the look: UIDNEXT moved, yet nothing is new (a search up to
    // `*` would give the last old one).
    assert!(to_self("Stearsa de pe telefon"), "test email-noi: trimite cea stearsa");
    assert!(run(&["email", "noi"]) == 0 && fs::read_all(notice).unwrap_or_default() == text, "test email-noi: una stearsa nu e noua");
    // P6-517: the notice counts everything since INBOX was last shown, and a long subject with diacritics fits the bar.
    assert!(to_self("Ședința de mâine și mâncărurile așteptate în sală, la etajul întâi"), "test email-noi: trimite a doua");
    assert!(run(&["email", "noi"]) == 0, "test email-noi: a doua scrisoare");
    let text = fs::read_all(notice).unwrap_or_default();
    assert!(text.starts_with("2 scrisori noi, ultima de la Proba Cyber: Ședința de mâine și mâncărurile așteptat~\n".as_bytes()) && text.ends_with(b"\n2\n"), "test email-noi: vestea adunata {:?}", core::str::from_utf8(&text));
    serial_println!("test: email-noi: din terminal OK");

    // The desktop shows the notice; a click on it opens the window, whose INBOX list takes it away.
    let desk = proc::spawn_path("/bin/desktop", &["desktop"]).expect("test: /bin/desktop");
    sched::sleep_ms(2500);
    serial_println!("EMAIL-NOI: captura");
    sched::sleep_ms(1500); // the harness saves the screen now
    let (_, h) = ui::screen_size().expect("test: fara ecran");
    let (cx, cy) = ui::cursor().expect("test: serverul grafic nu merge");
    push_mouse(MouseEvent { dx: (450 - cx as isize) as i16, dy: ((h - 16) as isize - cy as isize) as i16, buttons: 0 });
    push_mouse(MouseEvent { dx: 0, dy: 0, buttons: 1 });
    push_mouse(MouseEvent { dx: 0, dy: 0, buttons: 0 });
    let deadline = arch::x86_64::apic::ticks() + 30 * arch::x86_64::apic::HZ;
    while fs::kind(notice).is_ok() {
        assert!(arch::x86_64::apic::ticks() < deadline, "test email-noi: vestea nu a plecat dupa clic");
        sched::sleep_ms(100);
    }
    sched::sleep_ms(1500); // the window's list
    if let Some((app, _)) = ui::top_window().filter(|(o, _)| *o != desk) {
        push_key(Key::Escape);
        proc::wait(app);
    }
    proc::kill(desk);
    proc::wait(desk);
    serial_println!("test: email-noi: bara si fereastra OK");

    // The watch: two more came; it looks at once when it starts.
    assert!(to_self("Prima din doua") && to_self("A doua din doua"), "test email-noi: trimite doua");
    let watch = proc::spawn_path("/bin/email", &["email", "veghe", "5"]).expect("test: email veghe");
    let deadline = arch::x86_64::apic::ticks() + 30 * arch::x86_64::apic::HZ;
    while fs::kind(notice).is_err() {
        assert!(arch::x86_64::apic::ticks() < deadline, "test email-noi: veghea nu a gasit nimic");
        sched::sleep_ms(100);
    }
    sched::sleep_ms(300);
    proc::kill(watch);
    proc::wait(watch);
    let text = fs::read_all(notice).unwrap_or_default();
    assert!(text.starts_with(b"2 scrisori noi, ultima de la Proba Cyber: A doua din doua\n"), "test email-noi: vestea veghii {:?}", core::str::from_utf8(&text));
    assert!(run(&["email", "lista", "3"]) == 0 && fs::kind(notice).is_err(), "test email-noi: lista ia vestea");
    assert!(run(&["email", "noi"]) == 0, "test email-noi: dupa lista nimic nou");
    fs::flush("/disk").expect("test: golirea discului");
    serial_println!("test: email-noi OK");
}

/// P6-TUF-102, scenario `email-mutare`: messages moved out of INBOX. In the window: Delete sends the selected one to
/// the trash (`Coș`, \\Trash), Ctrl+M + a folder moves the open one to `Arhivă`, Ctrl+M + Esc gives up. In the
/// terminal: the folders as they are now, nothing deleted from the trash, a message brought back from it, refusals.
#[cfg(feature = "test-email-mutare")]
fn test_email_move() {
    use drivers::keyboard::{Key, push_key};
    assert!(net::wait_ready(5000), "test: DHCP nu a dat nicio adresa");
    add_test_root();
    let put = |path: &str, data: &[u8]| {
        let _ = fs::remove(path);
        fs::create(path, fs::Kind::File).expect("test email: fisier");
        fs::write(path, 0, data).expect("test email: scriere");
    };
    put(
        "/etc/email.conf",
        b"# test: the test mail server (an invented account)\nimap = test.cyber.local\nimap_port = 18453\n\
smtp = test.cyber.local\nsmtp_port = 18454\nutilizator = proba@cyber.local\nnume = Proba Cyber\nadresa = 10.0.2.2\n\
parola = /etc/email.parola\n",
    );
    put("/etc/email.parola", b"parola-de-proba\n");
    let run = |args: &[&str]| -> i64 {
        let app = proc::spawn_path("/bin/email", args).expect("test: /bin/email");
        let code = proc::wait(app);
        serial_println!("test: email {} -> {}", args[1..].join(" "), code);
        code
    };
    let key = |k: Key, ms: u64| {
        push_key(k);
        sched::sleep_ms(ms);
    };
    let app = proc::spawn_path("/bin/email", &["email"]).expect("test: /bin/email");
    let deadline = arch::x86_64::apic::ticks() + 10 * arch::x86_64::apic::HZ;
    while !ui::top_window().is_some_and(|(o, _)| o == app) {
        assert!(arch::x86_64::apic::ticks() < deadline, "test email-mutare: fereastra nu apare");
        sched::sleep_ms(50);
    }
    sched::sleep_ms(300);
    // The keys wait in the window's queue while it talks to the server.
    // The newest (3, Factură) to the trash; the key held down (its repeats wait too) still moves only this one (P6-520).
    key(Key::Delete, 20);
    key(Key::Delete, 20);
    key(Key::Delete, 20);
    key(Key::Enter, 100); // the newest now: 2
    key(Key::Ctrl('m'), 3000);
    key(Key::Down, 300); // INBOX, Arhivă
    serial_println!("EMAIL-MUTARE: captura");
    sched::sleep_ms(1500); // the harness saves the screen now
    key(Key::Enter, 100); // 2 to Arhivă
    key(Key::Ctrl('m'), 100);
    key(Key::Escape, 100); // given up
    // P6-520: a letter begun while choosing the folder gives the move up too; Ctrl+X in the search box moves nothing.
    key(Key::Ctrl('m'), 100);
    key(Key::Ctrl('n'), 100);
    key(Key::Escape, 100); // the empty letter: back to the list, not to the folders
    key(Key::Ctrl('f'), 100);
    key(Key::Ctrl('x'), 100);
    key(Key::Escape, 100); // the search box
    key(Key::Escape, 3000);
    assert!(proc::wait(app) == 0, "test email-mutare: fereastra nu iese cu 0");
    serial_println!("test: email-mutare: fereastra OK");

    assert!(run(&["email", "lista"]) == 0, "test email-mutare: INBOX");
    assert!(run(&["email", "dosar", "Co\u{219}", "lista"]) == 0, "test email-mutare: cosul");
    assert!(run(&["email", "dosar", "Arhiv\u{103}", "lista"]) == 0, "test email-mutare: Arhiva");
    assert!(run(&["email", "dosar", "Co\u{219}", "sterge", "1"]) == 1, "test email-mutare: din cos nu se sterge");
    assert!(run(&["email", "dosar", "Co\u{219}", "muta", "1", "INBOX"]) == 0, "test email-mutare: inapoi din cos");
    assert!(run(&["email", "noi"]) == 0, "test email-mutare: cea adusa inapoi nu e noua"); // P6-520
    assert!(run(&["email", "muta", "1", "Nu-exista"]) == 1, "test email-mutare: dosar care nu exista");
    assert!(run(&["email", "sterge", "9"]) == 1, "test email-mutare: scrisoare care nu exista");
    assert!(run(&["email", "sterge", "1"]) == 0, "test email-mutare: sterge din terminal");
    assert!(run(&["email", "lista"]) == 0, "test email-mutare: INBOX la sfarsit");
    serial_println!("test: email-mutare OK");
}

/// P6-585, scenario `email-proba`: `email proba` against the test server, which puts a letter in INBOX 8 s after it
/// gets it (`--intarzie 8`). (a) waiting 5 s = PICA at step 4; (b) waiting 60 s = TRECE, and the letter of (a), which
/// comes meanwhile with another code, is not taken for its own; (c) a wrong password = PICA at step 1, nothing sent;
/// (d) the person's mail never shows in what it prints (no sender, no subject of theirs).
#[cfg(feature = "test-email-proba")]
fn test_email_check() {
    assert!(net::wait_ready(5000), "test: DHCP nu a dat nicio adresa");
    add_test_root();
    let put = |path: &str, data: &[u8]| {
        let _ = fs::remove(path);
        fs::create(path, fs::Kind::File).expect("test email: fisier");
        fs::write(path, 0, data).expect("test email: scriere");
    };
    put(
        "/etc/email.conf",
        b"# test: the test mail server (an invented account)\nimap = test.cyber.local\nimap_port = 18453\n\
smtp = test.cyber.local\nsmtp_port = 18454\nutilizator = proba@cyber.local\nnume = Proba Cyber\nadresa = 10.0.2.2\n\
parola = /etc/email.parola\n",
    );
    put("/etc/email.parola", b"parola-de-proba\n");
    let run = |args: &[&str]| -> i64 {
        let app = proc::spawn_path("/bin/email", args).expect("test: /bin/email");
        let code = proc::wait(app);
        serial_println!("test: email {} -> {}", args[1..].join(" "), code);
        code
    };
    assert!(run(&["email", "proba", "5"]) == 1, "test email-proba: a trecut fara scrisoarea intoarsa");
    assert!(run(&["email", "proba", "60"]) == 0, "test email-proba: nu trece");
    // Both test letters are now in INBOX (3 + 2); the book of addresses was not touched.
    assert!(run(&["email", "lista", "2"]) == 0, "test email-proba: lista");
    assert!(fs::kind("/disk/email/adrese.txt").is_err(), "test email-proba: agenda atinsa");
    serial_println!("test: email-proba: agenda neatinsa");
    put("/etc/email.parola", b"parola-gresita\n");
    assert!(run(&["email", "proba"]) == 1, "test email-proba: parola gresita");
    serial_println!("test: email-proba OK");
}

/// P6-547, scenario `email-agrafa`: which letters get the paperclip (P6-TUF-115). The list and the reader must say the
/// same: a PDF sent alone (4), multipart/mixed in capitals on the next header line (5) and a named text (7) have a file;
/// one text in two forms (6) has none. The window: the clip next to a star, and a long subject that stops before it.
#[cfg(feature = "test-email-agrafa")]
fn test_email_clip() {
    use drivers::keyboard::{Key, push_key};
    assert!(net::wait_ready(5000), "test: DHCP nu a dat nicio adresa");
    add_test_root();
    let put = |path: &str, data: &[u8]| {
        let _ = fs::remove(path);
        fs::create(path, fs::Kind::File).expect("test email: fisier");
        fs::write(path, 0, data).expect("test email: scriere");
    };
    put(
        "/etc/email.conf",
        b"# test: the test mail server (an invented account)\nimap = test.cyber.local\nimap_port = 18453\n\
smtp = test.cyber.local\nsmtp_port = 18454\nutilizator = proba@cyber.local\nnume = Proba Cyber\nadresa = 10.0.2.2\n\
parola = /etc/email.parola\n",
    );
    put("/etc/email.parola", b"parola-de-proba\n");
    let run = |args: &[&str]| {
        let app = proc::spawn_path("/bin/email", args).expect("test: /bin/email");
        assert!(proc::wait(app) == 0, "test email-agrafa: {:?}", args);
        serial_println!("test: email {} -> 0", args[1..].join(" "));
    };
    run(&["email", "stea", "5"]);
    run(&["email", "lista"]);
    for n in ["4", "5", "6", "7"] {
        run(&["email", "citeste", n]);
    }
    let app = proc::spawn_path("/bin/email", &["email"]).expect("test: /bin/email");
    let deadline = arch::x86_64::apic::ticks() + 10 * arch::x86_64::apic::HZ;
    while !ui::top_window().is_some_and(|(o, _)| o == app) {
        assert!(arch::x86_64::apic::ticks() < deadline, "test email-agrafa: fereastra nu apare");
        sched::sleep_ms(50);
    }
    sched::sleep_ms(3000);
    serial_println!("EMAIL-AGRAFA: captura");
    sched::sleep_ms(2000);
    push_key(Key::Escape);
    assert!(proc::wait(app) == 0, "test email-agrafa: fereastra nu iese cu 0");
    serial_println!("test: email-agrafa OK");
}

/// P6-TUF-109, scenario `email-stea`: the star on important messages (`\Flagged`, kept by the server, so the phone shows
/// it too). The terminal: `email stea 2`, the list shows `[stea]`, a message that is not there is refused. The window:
/// the list draws the star (screenshot after Ctrl+I put one on 3 as well), Ctrl+I on the open message takes it away,
/// held down it changes once; Ctrl+U and Ctrl+I at once = both (P6-536). Then `email fara-stea 2` and `email dosar Arhivă stea 1`.
#[cfg(feature = "test-email-stea")]
fn test_email_star() {
    use drivers::keyboard::{Key, push_key};
    assert!(net::wait_ready(5000), "test: DHCP nu a dat nicio adresa");
    add_test_root();
    let put = |path: &str, data: &[u8]| {
        let _ = fs::remove(path);
        fs::create(path, fs::Kind::File).expect("test email: fisier");
        fs::write(path, 0, data).expect("test email: scriere");
    };
    put(
        "/etc/email.conf",
        b"# test: the test mail server (an invented account)\nimap = test.cyber.local\nimap_port = 18453\n\
smtp = test.cyber.local\nsmtp_port = 18454\nutilizator = proba@cyber.local\nnume = Proba Cyber\nadresa = 10.0.2.2\n\
parola = /etc/email.parola\n",
    );
    put("/etc/email.parola", b"parola-de-proba\n");
    let run = |args: &[&str]| -> i64 {
        let app = proc::spawn_path("/bin/email", args).expect("test: /bin/email");
        let code = proc::wait(app);
        serial_println!("test: email {} -> {}", args[1..].join(" "), code);
        code
    };
    let key = |k: Key, ms: u64| {
        push_key(k);
        sched::sleep_ms(ms);
    };
    assert!(run(&["email", "stea", "2"]) == 0, "test email-stea: stea 2");
    assert!(run(&["email", "lista"]) == 0, "test email-stea: lista");
    assert!(run(&["email", "fara-stea", "9"]) == 1, "test email-stea: scrisoare care nu exista");
    // P6-536: a subject as long as the row, with a star (it must not run under it); a folder that keeps no star says so.
    put("/disk/t.txt", b"Proba.\n");
    let long = "Un subiect foarte lung, cat tot randul listei, ca sa se vada ca litera lui de la capat nu intra sub stea";
    assert!(run(&["email", "trimite", "proba@cyber.local", long, "/disk/t.txt"]) == 0, "test email-stea: trimite");
    assert!(run(&["email", "stea", "4"]) == 0, "test email-stea: stea 4");
    assert!(run(&["email", "dosar", "Arhiv\u{103}", "muta", "2", "Proiect 01"]) == 0, "test email-stea: muta");
    assert!(run(&["email", "dosar", "Proiect 01", "stea", "1"]) == 1, "test email-stea: dosar fara stele");
    serial_println!("test: email-stea: terminal OK");

    let app = proc::spawn_path("/bin/email", &["email"]).expect("test: /bin/email");
    let deadline = arch::x86_64::apic::ticks() + 10 * arch::x86_64::apic::HZ;
    while !ui::top_window().is_some_and(|(o, _)| o == app) {
        assert!(arch::x86_64::apic::ticks() < deadline, "test email-stea: fereastra nu apare");
        sched::sleep_ms(50);
    }
    sched::sleep_ms(3000); // the list from the server
    key(Key::Down, 300); // from 4, the newest, to 3
    key(Key::Ctrl('i'), 4000); // 3 gets a star too
    serial_println!("EMAIL-STEA: captura");
    sched::sleep_ms(1500); // the harness saves the screen now
    key(Key::Enter, 4000); // 3 open
    for _ in 0..4 {
        key(Key::Ctrl('i'), 50); // held down: the star goes once
    }
    sched::sleep_ms(4000);
    key(Key::Ctrl('u'), 50); // P6-536: right after one another, both count
    key(Key::Ctrl('i'), 6000);
    serial_println!("EMAIL-STEA: scrisoarea deschisa");
    sched::sleep_ms(1500);
    key(Key::Escape, 300);
    // In the search box Ctrl+I touches no message.
    key(Key::Ctrl('f'), 100);
    key(Key::Ctrl('i'), 100);
    key(Key::Escape, 100);
    key(Key::Escape, 3000);
    assert!(proc::wait(app) == 0, "test email-stea: fereastra nu iese cu 0");
    serial_println!("test: email-stea: fereastra OK");

    assert!(run(&["email", "lista"]) == 0, "test email-stea: lista dupa fereastra");
    assert!(run(&["email", "fara-stea", "2"]) == 0, "test email-stea: fara-stea 2");
    assert!(run(&["email", "dosar", "Arhiv\u{103}", "stea", "1"]) == 0, "test email-stea: Arhiva");
    assert!(run(&["email", "dosar", "Arhiv\u{103}", "lista"]) == 0, "test email-stea: Arhiva lista");
    serial_println!("test: email-stea OK");
}

/// P6-TUF-111, scenario `email-alese`: several messages chosen at once (Space, Ctrl+A), then one key for all of them.
/// At the start (the test server, with a trash) INBOX has 3 messages, 2 and 3 not read. The window: 3 and 2 chosen
/// (screenshot), Ctrl+I stars both; Ctrl+A + Ctrl+U = all read, again = all unread; Esc lets a choice go; 3 and 2
/// chosen, 2 moved away from the terminal meanwhile (the phone, say), Del moves 3 alone and says so; the last one to
/// the archive with Ctrl+M. Then the trash and the archive from the terminal.
#[cfg(feature = "test-email-alese")]
fn test_email_chosen() {
    use drivers::keyboard::{Key, push_key};
    assert!(net::wait_ready(5000), "test: DHCP nu a dat nicio adresa");
    add_test_root();
    let put = |path: &str, data: &[u8]| {
        let _ = fs::remove(path);
        fs::create(path, fs::Kind::File).expect("test email: fisier");
        fs::write(path, 0, data).expect("test email: scriere");
    };
    put(
        "/etc/email.conf",
        b"# test: the test mail server (an invented account)\nimap = test.cyber.local\nimap_port = 18453\n\
smtp = test.cyber.local\nsmtp_port = 18454\nutilizator = proba@cyber.local\nnume = Proba Cyber\nadresa = 10.0.2.2\n\
parola = /etc/email.parola\n",
    );
    put("/etc/email.parola", b"parola-de-proba\n");
    let run = |args: &[&str]| -> i64 {
        let app = proc::spawn_path("/bin/email", args).expect("test: /bin/email");
        let code = proc::wait(app);
        serial_println!("test: email {} -> {}", args[1..].join(" "), code);
        code
    };
    let key = |k: Key, ms: u64| {
        push_key(k);
        sched::sleep_ms(ms);
    };
    let app = proc::spawn_path("/bin/email", &["email"]).expect("test: /bin/email");
    let deadline = arch::x86_64::apic::ticks() + 10 * arch::x86_64::apic::HZ;
    while !ui::top_window().is_some_and(|(o, _)| o == app) {
        assert!(arch::x86_64::apic::ticks() < deadline, "test email-alese: fereastra nu apare");
        sched::sleep_ms(50);
    }
    sched::sleep_ms(3000); // the list from the server: 3, 2, 1
    key(Key::Char(' '), 200); // 3 chosen
    key(Key::Char(' '), 500); // 2 chosen
    serial_println!("EMAIL-ALESE: captura");
    sched::sleep_ms(1500); // the harness saves the screen now
    key(Key::Ctrl('i'), 4000); // both starred
    key(Key::Ctrl('a'), 300); // all three
    key(Key::Ctrl('u'), 4000); // some unread: all read
    key(Key::Ctrl('a'), 300);
    key(Key::Ctrl('u'), 4000); // all read: all unread
    key(Key::Char(' '), 200);
    key(Key::Escape, 300); // the choice goes, the window stays
    key(Key::Home, 100);
    key(Key::Char(' '), 200);
    key(Key::Char(' '), 500); // 3 and 2 chosen again
    assert!(run(&["email", "sterge", "2"]) == 0, "test email-alese: 2 mutata din terminal");
    key(Key::Delete, 4000); // only 3 is still there
    key(Key::Char(' '), 300); // the last one
    key(Key::Ctrl('m'), 3000);
    key(Key::Down, 300); // INBOX, Arhivă
    key(Key::Enter, 4000);
    key(Key::Escape, 3000); // nothing chosen, nothing searched: closes
    assert!(proc::wait(app) == 0, "test email-alese: fereastra nu iese cu 0");
    serial_println!("test: email-alese: fereastra OK");
    assert!(run(&["email", "dosar", "Co\u{219}", "lista"]) == 0, "test email-alese: cosul");
    assert!(run(&["email", "dosar", "Arhiv\u{103}", "lista"]) == 0, "test email-alese: Arhiva");
    serial_println!("test: email-alese OK");
}

/// P6-538, scenario `email-alese-refuz`: several messages at once, when the server refuses (no trash; message 1 cannot be
/// moved; the archive made again between the list and the key). Ctrl+T with Ctrl+A right after it: both count. Del: no
/// trash, the two stay chosen, so Ctrl+I then stars them. All three to the archive: two go, the third is refused, the
/// window says both and keeps it chosen. In the archive, Space held down to the last row leaves all four chosen, and
/// Ctrl+U does nothing, because the UIDs may mean other messages now.
#[cfg(feature = "test-email-alese-refuz")]
fn test_email_chosen_refused() {
    use drivers::keyboard::{Key, push_key};
    assert!(net::wait_ready(5000), "test: DHCP nu a dat nicio adresa");
    add_test_root();
    let put = |path: &str, data: &[u8]| {
        let _ = fs::remove(path);
        fs::create(path, fs::Kind::File).expect("test email: fisier");
        fs::write(path, 0, data).expect("test email: scriere");
    };
    put(
        "/etc/email.conf",
        b"# test: the test mail server (an invented account)\nimap = test.cyber.local\nimap_port = 18453\n\
smtp = test.cyber.local\nsmtp_port = 18454\nutilizator = proba@cyber.local\nnume = Proba Cyber\nadresa = 10.0.2.2\n\
parola = /etc/email.parola\n",
    );
    put("/etc/email.parola", b"parola-de-proba\n");
    let key = |k: Key, ms: u64| {
        push_key(k);
        sched::sleep_ms(ms);
    };
    let app = proc::spawn_path("/bin/email", &["email"]).expect("test: /bin/email");
    let deadline = arch::x86_64::apic::ticks() + 10 * arch::x86_64::apic::HZ;
    while !ui::top_window().is_some_and(|(o, _)| o == app) {
        assert!(arch::x86_64::apic::ticks() < deadline, "test email-alese-refuz: fereastra nu apare");
        sched::sleep_ms(50);
    }
    sched::sleep_ms(3000); // the list from the server: 3, 2, 1
    key(Key::Ctrl('t'), 50); // only unread: 3 and 2
    key(Key::Ctrl('a'), 4000); // both, though asked while the list was still coming
    key(Key::Delete, 4000); // no trash: refused, still chosen
    key(Key::Ctrl('i'), 4000); // so they get the star
    key(Key::Escape, 3000); // the whole list
    key(Key::Ctrl('a'), 300);
    key(Key::Ctrl('m'), 3000);
    key(Key::Down, 300); // INBOX, Arhivă
    key(Key::Enter, 4000); // 3 and 2 go, 1 is refused and stays chosen
    serial_println!("EMAIL-ALESE-REFUZ: captura");
    sched::sleep_ms(1500); // the harness saves the screen now
    key(Key::Escape, 300); // "nicio scrisoare aleasa": it was still chosen
    key(Key::Ctrl('d'), 3000);
    key(Key::Down, 300);
    key(Key::Enter, 3000); // the archive: 4 messages
    for _ in 0..9 {
        key(Key::Char(' '), 50); // held down, past the last row
    }
    sched::sleep_ms(500);
    key(Key::Ctrl('u'), 4000); // another UIDVALIDITY: nothing marked
    key(Key::Escape, 300);
    key(Key::Escape, 3000);
    assert!(proc::wait(app) == 0, "test email-alese-refuz: fereastra nu iese cu 0");
    serial_println!("test: email-alese-refuz: fereastra OK");
    let app = proc::spawn_path("/bin/email", &["email", "dosar", "Arhiv\u{103}", "lista"]).expect("test: /bin/email");
    assert!(proc::wait(app) == 0, "test email-alese-refuz: Arhiva");
    serial_println!("test: email-alese-refuz OK");
}

/// P6-TUF-112, scenario `email-fisiere`: the attachments chosen from the files' list, not typed. On the disk:
/// /disk/acte with two files and the folder `vechi` (one file). The window: a new letter; in "Atasamente" "ac" narrows
/// the disk's list to `acte/`, Enter opens it; Down three times + Enter takes factura.txt (screenshot: the list again,
/// in the same folder, without it); "p" + Tab takes poza.png; `vechi/` opened, ".." back up, opened again, nota.txt
/// taken; Tab goes on to the text (nothing chosen), the letter is sent. Back from the test server as message 4, its
/// three attachments are saved from the terminal and compared byte for byte.
#[cfg(feature = "test-email-fisiere")]
fn test_email_files() {
    use drivers::keyboard::{Key, push_key};
    assert!(net::wait_ready(5000), "test: DHCP nu a dat nicio adresa");
    add_test_root();
    let put = |path: &str, data: &[u8]| {
        let _ = fs::remove(path);
        fs::create(path, fs::Kind::File).expect("test email: fisier");
        fs::write(path, 0, data).expect("test email: scriere");
    };
    put(
        "/etc/email.conf",
        b"# test: the test mail server (an invented account)\nimap = test.cyber.local\nimap_port = 18453\n\
smtp = test.cyber.local\nsmtp_port = 18454\nutilizator = proba@cyber.local\nnume = Proba Cyber\nadresa = 10.0.2.2\n\
parola = /etc/email.parola\n",
    );
    put("/etc/email.parola", b"parola-de-proba\n");
    for d in ["/disk/acte", "/disk/acte/vechi"] {
        if fs::kind(d).is_err() {
            fs::create(d, fs::Kind::Dir).expect("test email-fisiere: dosar");
        }
    }
    let factura: alloc::vec::Vec<u8> = (0..1500u32).map(|i| b'a' + (i % 26) as u8).collect();
    let poza: alloc::vec::Vec<u8> = (0..4000u32).map(|i| ((i * 11 + 5) % 256) as u8).collect();
    put("/disk/acte/factura.txt", &factura);
    put("/disk/acte/poza.png", &poza);
    put("/disk/acte/vechi/nota.txt", b"o nota veche\n");
    let run = |args: &[&str]| -> i64 {
        let app = proc::spawn_path("/bin/email", args).expect("test: /bin/email");
        let code = proc::wait(app);
        serial_println!("test: email {} -> {}", args[1..].join(" "), code);
        code
    };
    let key = |k: Key, ms: u64| {
        push_key(k);
        sched::sleep_ms(ms);
    };
    let typ = |t: &str| {
        for ch in t.chars() {
            key(if ch == '\t' { Key::Tab } else { Key::Char(ch) }, 40);
        }
    };
    let app = proc::spawn_path("/bin/email", &["email"]).expect("test: /bin/email");
    let deadline = arch::x86_64::apic::ticks() + 10 * arch::x86_64::apic::HZ;
    while !ui::top_window().is_some_and(|(o, _)| o == app) {
        assert!(arch::x86_64::apic::ticks() < deadline, "test email-fisiere: fereastra nu apare");
        sched::sleep_ms(50);
    }
    sched::sleep_ms(3000); // the list from the server
    key(Key::Ctrl('n'), 300);
    typ("ana@exemplu.ro\tActele\t");
    typ("ac");
    key(Key::Enter, 300); // acte/ opened: .., vechi/, factura.txt, poza.png
    key(Key::Down, 100);
    key(Key::Down, 100);
    key(Key::Down, 100);
    key(Key::Enter, 500); // factura.txt
    serial_println!("EMAIL-FISIERE: captura");
    sched::sleep_ms(1500); // the harness saves the screen now
    typ("p\t"); // poza.png
    key(Key::Down, 100);
    key(Key::Down, 100);
    key(Key::Enter, 300); // vechi/
    key(Key::Down, 100);
    key(Key::Enter, 300); // .. = acte again
    key(Key::Down, 100);
    key(Key::Down, 100);
    key(Key::Enter, 300); // vechi/
    key(Key::Down, 100);
    key(Key::Down, 100);
    key(Key::Enter, 300); // nota.txt
    typ("\tIata actele.");
    key(Key::Ctrl('t'), 6000);
    key(Key::Escape, 3000);
    assert!(proc::wait(app) == 0, "test email-fisiere: fereastra nu iese cu 0");
    serial_println!("test: email-fisiere: fereastra OK");
    assert!(run(&["email", "atasamente", "4", "/disk/inapoi"]) == 0, "test email-fisiere: atasamentele");
    for (name, want) in [("factura.txt", &factura[..]), ("poza.png", &poza[..]), ("nota.txt", &b"o nota veche\n"[..])] {
        let got = fs::read_all(&alloc::format!("/disk/inapoi/{}", name)).unwrap_or_default();
        assert!(got == want, "test email-fisiere: {} are alti octeti ({} o)", name, got.len());
    }
    serial_println!("test: email-fisiere OK");
}

/// P6-540, scenario `email-fisiere-capcane`: what the files' list must not do. The password (/disk/email.parola) is not
/// listed ("email.p" + Enter takes nothing) and is refused when typed. /disk/acte/poza typed whole stays itself at Tab (there is
/// a poza.png too). "Contract, final.pdf" goes in quotes. /disk/acte/multe holds more names than 16 KiB: its last file is
/// still found; a folder left in the field is refused by name. Enter held down on a file does not go on to the text (the
/// next name still lands in the field); a name typed whole without its folder is taken. Back from the server, byte for byte.
#[cfg(feature = "test-email-fisiere-capcane")]
fn test_email_files_traps() {
    use drivers::keyboard::{Key, push_key};
    assert!(net::wait_ready(5000), "test: DHCP nu a dat nicio adresa");
    add_test_root();
    let put = |path: &str, data: &[u8]| {
        let _ = fs::remove(path);
        fs::create(path, fs::Kind::File).expect("test email: fisier");
        fs::write(path, 0, data).expect("test email: scriere");
    };
    put(
        "/etc/email.conf",
        b"# test: the test mail server (an invented account)\nimap = test.cyber.local\nimap_port = 18453\n\
smtp = test.cyber.local\nsmtp_port = 18454\nutilizator = proba@cyber.local\nnume = Proba Cyber\nadresa = 10.0.2.2\n\
parola = /disk/email.parola\n",
    );
    put("/disk/email.parola", b"parola-de-proba\n");
    for d in ["/disk/acte", "/disk/acte/multe"] {
        if fs::kind(d).is_err() {
            fs::create(d, fs::Kind::Dir).expect("test email-fisiere-capcane: dosar");
        }
    }
    put("/disk/acte/poza", b"poza fara extensie\n");
    put("/disk/acte/poza.png", b"poza cu extensie\n");
    put("/disk/acte/Contract, final.pdf", b"contractul\n");
    for i in 0..220 {
        put(&alloc::format!("/disk/acte/multe/fotografie din vacanta de la mare, ziua a doua, dimineata, numarul {:04}.jpg", i), b"");
    }
    put("/disk/acte/multe/zz-nota.txt", b"nota\n");
    put("/disk/acte/multe/zz-ultima.txt", b"ultima\n");
    let run = |args: &[&str]| -> i64 {
        let app = proc::spawn_path("/bin/email", args).expect("test: /bin/email");
        let code = proc::wait(app);
        serial_println!("test: email {} -> {}", args[1..].join(" "), code);
        code
    };
    let key = |k: Key, ms: u64| {
        push_key(k);
        sched::sleep_ms(ms);
    };
    let typ = |t: &str| {
        for ch in t.chars() {
            key(if ch == '\t' { Key::Tab } else { Key::Char(ch) }, 40);
        }
    };
    let app = proc::spawn_path("/bin/email", &["email"]).expect("test: /bin/email");
    let deadline = arch::x86_64::apic::ticks() + 10 * arch::x86_64::apic::HZ;
    while !ui::top_window().is_some_and(|(o, _)| o == app) {
        assert!(arch::x86_64::apic::ticks() < deadline, "test email-fisiere-capcane: fereastra nu apare");
        sched::sleep_ms(50);
    }
    sched::sleep_ms(3000); // the list from the server
    key(Key::Ctrl('n'), 300);
    typ("ana@exemplu.ro\tCapcane\t");
    typ("email.p");
    key(Key::Enter, 300); // nothing to take: on to the text
    key(Key::Up, 300); // back
    for _ in 0.."email.p".len() {
        key(Key::Backspace, 40);
    }
    typ("/disk/email.parola");
    key(Key::Ctrl('t'), 1000); // refused
    for _ in 0.."/disk/email.parola".len() {
        key(Key::Backspace, 40);
    }
    typ("/disk/acte/poza\t"); // whole: on to the text
    key(Key::Up, 300);
    typ(", Co");
    key(Key::Enter, 500); // "Contract, final.pdf"
    typ("mul");
    key(Key::Enter, 500); // multe/
    key(Key::Ctrl('t'), 1000); // a folder: refused
    serial_println!("EMAIL-CAPCANE: captura");
    sched::sleep_ms(1500); // the harness saves the screen now
    typ("zz-u");
    for _ in 0..10 {
        key(Key::Enter, 50); // held down
    }
    sched::sleep_ms(500);
    typ("zz-nota.txt"); // without its folder, whole: taken too
    key(Key::Enter, 500);
    typ("/disk/acte/poza.png");
    key(Key::Ctrl('t'), 6000);
    key(Key::Escape, 3000);
    assert!(proc::wait(app) == 0, "test email-fisiere-capcane: fereastra nu iese cu 0");
    serial_println!("test: email-fisiere-capcane: fereastra OK");
    assert!(run(&["email", "atasamente", "4", "/disk/inapoi"]) == 0, "test email-fisiere-capcane: atasamentele");
    for (name, want) in [("poza", &b"poza fara extensie\n"[..]), ("poza.png", b"poza cu extensie\n"), ("Contract, final.pdf", b"contractul\n"), ("zz-ultima.txt", b"ultima\n"), ("zz-nota.txt", b"nota\n")] {
        let got = fs::read_all(&alloc::format!("/disk/inapoi/{}", name)).unwrap_or_default();
        assert!(got == want, "test email-fisiere-capcane: {} are alti octeti ({} o)", name, got.len());
    }
    assert!(run(&["email", "trimite", "ana@exemplu.ro", "Parola", "/disk/acte/poza", "/disk/EMAIL.PAROLA"]) != 0, "test email-fisiere-capcane: parola trimisa");
    serial_println!("test: email-fisiere-capcane OK");
}

/// P6-TUF-113, scenario `email-deschide`: an attachment opened straight from the message, in its program. From the
/// terminal a letter to oneself with nota.txt, tabel.csv and date.bin (message 4); /disk/email/deschise/tabel.csv is
/// already there with other bytes. The window: message 4; 9 = no such attachment; 3 = date.bin, no program for it,
/// kept (screenshot); 1 = the editor (stopped by the test), 1 again = the same copy, no second one; 2 = the tables on
/// tabel-2.csv; message 3: 1 = the picture viewer on its PNG.
#[cfg(feature = "test-email-deschide")]
fn test_email_open() {
    use drivers::keyboard::{Key, push_key};
    use input::{MouseEvent, push_mouse};
    assert!(net::wait_ready(5000), "test: DHCP nu a dat nicio adresa");
    add_test_root();
    let put = |path: &str, data: &[u8]| {
        let _ = fs::remove(path);
        fs::create(path, fs::Kind::File).expect("test email: fisier");
        fs::write(path, 0, data).expect("test email: scriere");
    };
    put(
        "/etc/email.conf",
        b"# test: the test mail server (an invented account)\nimap = test.cyber.local\nimap_port = 18453\n\
smtp = test.cyber.local\nsmtp_port = 18454\nutilizator = proba@cyber.local\nnume = Proba Cyber\nadresa = 10.0.2.2\n\
parola = /etc/email.parola\n",
    );
    put("/etc/email.parola", b"parola-de-proba\n");
    for d in ["/disk/t", "/disk/email", "/disk/email/deschise"] {
        if fs::kind(d).is_err() {
            fs::create(d, fs::Kind::Dir).expect("test email-deschide: dosar");
        }
    }
    put("/disk/t/corp.txt", b"Trei fisiere.\n");
    put("/disk/t/nota.txt", b"o nota\n");
    put("/disk/t/tabel.csv", b"nume,suma\nAna,12\nIon,7\n");
    put("/disk/t/date.bin", &[0, 1, 2, 255, 0, 9]);
    put("/disk/email/deschise/tabel.csv", b"alt continut\n");
    let run = |args: &[&str]| -> i64 {
        let app = proc::spawn_path("/bin/email", args).expect("test: /bin/email");
        let code = proc::wait(app);
        serial_println!("test: email {} -> {}", args[1..].join(" "), code);
        code
    };
    let key = |k: Key, ms: u64| {
        push_key(k);
        sched::sleep_ms(ms);
    };
    assert!(run(&["email", "trimite", "proba@cyber.local", "Trei", "/disk/t/corp.txt", "/disk/t/nota.txt", "/disk/t/tabel.csv", "/disk/t/date.bin"]) == 0, "test email-deschide: trimite");
    let app = proc::spawn_path("/bin/email", &["email"]).expect("test: /bin/email");
    let on_top = |owner: u64, what: &str| {
        let deadline = arch::x86_64::apic::ticks() + 10 * arch::x86_64::apic::HZ;
        while !ui::top_window().is_some_and(|(o, _)| o == owner) {
            assert!(arch::x86_64::apic::ticks() < deadline, "test email-deschide: {}", what);
            sched::sleep_ms(50);
        }
    };
    // The program the key started: its window on top, then stopped, so that the keys go to the mail window again.
    let opened = |what: &str| {
        let deadline = arch::x86_64::apic::ticks() + 15 * arch::x86_64::apic::HZ;
        let other = loop {
            if let Some((o, _)) = ui::top_window().filter(|(o, _)| *o != app) {
                break o;
            }
            assert!(arch::x86_64::apic::ticks() < deadline, "test email-deschide: {} nu s-a deschis", what);
            sched::sleep_ms(50);
        };
        sched::sleep_ms(1000);
        assert!(proc::kill(other), "test email-deschide: {}", what);
        on_top(app, "fereastra e-mailului nu revine");
        serial_println!("test: email-deschide: {} deschis", what);
    };
    on_top(app, "fereastra nu apare");
    sched::sleep_ms(3000); // the list from the server: 4, 3, 2, 1
    key(Key::Enter, 3000); // message 4
    key(Key::Char('9'), 300);
    key(Key::Char('3'), 1000);
    serial_println!("EMAIL-DESCHIDE: captura");
    sched::sleep_ms(1500); // the harness saves the screen now
    assert!(fs::read_all("/disk/email/deschise/date.bin").is_ok_and(|d| d == [0, 1, 2, 255, 0, 9]), "test email-deschide: date.bin");
    key(Key::Char('1'), 100);
    opened("nota.txt");
    key(Key::Char('1'), 100);
    opened("nota.txt");
    assert!(fs::kind("/disk/email/deschise/nota-2.txt").is_err(), "test email-deschide: a doua copie a notei");
    key(Key::Char('2'), 100);
    opened("tabel.csv");
    assert!(fs::read_all("/disk/email/deschise/tabel.csv").is_ok_and(|d| d == b"alt continut\n"), "test email-deschide: scris peste tabel.csv");
    assert!(fs::read_all("/disk/email/deschise/tabel-2.csv").is_ok_and(|d| d == b"nume,suma\nAna,12\nIon,7\n"), "test email-deschide: tabel-2.csv");
    // P6-TUF-114: a click on an attachment's line opens it. The message's lines: De la, Catre, Data, Subiect, the
    // "Atasamente" header (a click there does nothing), then [1] nota.txt, [2] tabel.csv, [3] date.bin.
    let click_line = |line: usize| {
        let (ox, oy) = ui::window_of(app).expect("test email-deschide: fereastra");
        let (x, y) = (ox + 100, oy + 40 + 8 + line * 22 + 11);
        let (cx, cy) = ui::cursor().expect("test: serverul grafic nu merge");
        push_mouse(MouseEvent { dx: (x as isize - cx as isize) as i16, dy: (y as isize - cy as isize) as i16, buttons: 0 });
        push_mouse(MouseEvent { dx: 0, dy: 0, buttons: 1 });
        push_mouse(MouseEvent { dx: 0, dy: 0, buttons: 0 });
        sched::sleep_ms(300);
    };
    click_line(4);
    assert!(ui::top_window().is_some_and(|(o, _)| o == app), "test email-deschide: clicul pe antet a deschis ceva");
    click_line(7);
    click_line(5);
    opened("nota.txt (clic)");
    key(Key::Escape, 300);
    key(Key::Down, 100);
    key(Key::Enter, 3000); // message 3, with the picture
    key(Key::Char('1'), 100);
    opened("poza");
    key(Key::Escape, 300);
    key(Key::Escape, 3000);
    assert!(proc::wait(app) == 0, "test email-deschide: fereastra nu iese cu 0");
    serial_println!("test: email-deschide OK");
}

/// P6-541, scenario `email-deschide-capcane`: what 1-9 must not do. From the terminal a letter to oneself with a text file
/// of a long name (130 letters, ends in ".txt"), a program named factura.pdf, a package and a 2nd text file (message 4).
/// 2 and 3 are refused and nothing is kept; 1 held down opens the editor once, on a name that still ends in .txt; 4 after it
/// opens its own file (another key is not lost). Then the saved letter (Ctrl+E) opened as a file: 1 uses the same copy.
#[cfg(feature = "test-email-deschide-capcane")]
fn test_email_open_traps() {
    use drivers::keyboard::{Key, push_key};
    assert!(net::wait_ready(5000), "test: DHCP nu a dat nicio adresa");
    add_test_root();
    let put = |path: &str, data: &[u8]| {
        let _ = fs::remove(path);
        fs::create(path, fs::Kind::File).expect("test email: fisier");
        fs::write(path, 0, data).expect("test email: scriere");
    };
    put(
        "/etc/email.conf",
        b"# test: the test mail server (an invented account)\nimap = test.cyber.local\nimap_port = 18453\n\
smtp = test.cyber.local\nsmtp_port = 18454\nutilizator = proba@cyber.local\nnume = Proba Cyber\nadresa = 10.0.2.2\n\
parola = /etc/email.parola\n",
    );
    put("/etc/email.parola", b"parola-de-proba\n");
    if fs::kind("/disk/t").is_err() {
        fs::create("/disk/t", fs::Kind::Dir).expect("test email-deschide-capcane: dosar");
    }
    let long = "proces verbal ".repeat(9); // 126 letters
    let long_path = alloc::format!("/disk/t/{}.txt", long.trim_end());
    let kept = alloc::format!("/disk/email/deschise/{}.txt", &long[..116].trim_end());
    put("/disk/t/corp.txt", b"Patru fisiere.\n");
    put(&long_path, b"un nume lung\n");
    put("/disk/t/factura.pdf", b"\x7fELF\x02\x01\x01 nu e o factura");
    put("/disk/t/joc.cum", b"CUM nu e un document");
    put("/disk/t/nota.txt", b"o nota\n");
    let app = proc::spawn_path("/bin/email", &["email", "trimite", "proba@cyber.local", "Capcane", "/disk/t/corp.txt", &long_path, "/disk/t/factura.pdf", "/disk/t/joc.cum", "/disk/t/nota.txt"])
        .expect("test: /bin/email");
    assert!(proc::wait(app) == 0, "test email-deschide-capcane: trimite");
    let key = |k: Key, ms: u64| {
        push_key(k);
        sched::sleep_ms(ms);
    };
    let on_top = |owner: u64, what: &str| {
        let deadline = arch::x86_64::apic::ticks() + 10 * arch::x86_64::apic::HZ;
        while !ui::top_window().is_some_and(|(o, _)| o == owner) {
            assert!(arch::x86_64::apic::ticks() < deadline, "test email-deschide-capcane: {}", what);
            sched::sleep_ms(50);
        }
    };
    // The one program started: stopped, then no second window may come up.
    let opened_once = |app: u64, what: &str| {
        let deadline = arch::x86_64::apic::ticks() + 15 * arch::x86_64::apic::HZ;
        let other = loop {
            if let Some((o, _)) = ui::top_window().filter(|(o, _)| *o != app) {
                break o;
            }
            assert!(arch::x86_64::apic::ticks() < deadline, "test email-deschide-capcane: {} nu s-a deschis", what);
            sched::sleep_ms(50);
        };
        sched::sleep_ms(2500);
        assert!(proc::kill(other), "test email-deschide-capcane: {}", what);
        sched::sleep_ms(1000);
        on_top(app, "a doua fereastra dupa o singura apasare");
        serial_println!("test: email-deschide-capcane: {} deschis o data", what);
    };
    let app = proc::spawn_path("/bin/email", &["email"]).expect("test: /bin/email");
    on_top(app, "fereastra nu apare");
    sched::sleep_ms(3000); // the list from the server
    key(Key::Enter, 3000); // message 4
    key(Key::Char('2'), 1000);
    serial_println!("EMAIL-DESCHIDE-CAPCANE: captura");
    sched::sleep_ms(1500); // the harness saves the screen now
    key(Key::Char('3'), 1000);
    for bad in ["factura.pdf", "joc.cum"] {
        assert!(fs::kind(&alloc::format!("/disk/email/deschise/{}", bad)).is_err(), "test email-deschide-capcane: {} pastrat", bad);
    }
    for _ in 0..6 {
        push_key(Key::Char('1')); // held down, while the window is busy
    }
    opened_once(app, "numele lung");
    assert!(fs::read_all(&kept).is_ok_and(|d| d == b"un nume lung\n"), "test email-deschide-capcane: {}", kept);
    key(Key::Char('4'), 100);
    opened_once(app, "nota.txt");
    key(Key::Ctrl('e'), 1500); // the letter as a file
    key(Key::Escape, 300);
    key(Key::Escape, 3000);
    assert!(proc::wait(app) == 0, "test email-deschide-capcane: fereastra nu iese cu 0");
    let app = proc::spawn_path("/bin/email", &["email", "/disk/email/scrisoare-4.eml"]).expect("test: /bin/email");
    on_top(app, "scrisoarea din fisier nu apare");
    sched::sleep_ms(1000);
    key(Key::Char('4'), 100);
    opened_once(app, "nota.txt din .eml");
    assert!(fs::kind("/disk/email/deschise/nota-2.txt").is_err(), "test email-deschide-capcane: a doua copie a notei");
    assert!(proc::kill(app), "test email-deschide-capcane: fereastra .eml");
    // Gone for good before the next self-test counts the free memory (test_elf compares it before and after).
    proc::wait(app);
    serial_println!("test: email-deschide-capcane OK");
}

/// P6-544, scenario `email-clic-capcane`: what a click must not do. Three letters to oneself; the first (message 4, the
/// list's third row) has an attachment whose line lies, in the open letter, right under that row. A double click on the row
/// opens the letter only; a double click on the attachment's line opens it once; a double click on "Sterge" moves one
/// letter to the trash (the list has that button at the same place). Then a saved letter with 30 attachments: the strip
/// under the last line shown opens nothing, the tenth one opens by a click, and after one line of scroll the eleventh.
#[cfg(feature = "test-email-clic-capcane")]
fn test_email_click_traps() {
    use drivers::keyboard::{Key, push_key};
    use input::{MouseEvent, push_mouse};
    assert!(net::wait_ready(5000), "test: DHCP nu a dat nicio adresa");
    add_test_root();
    let put = |path: &str, data: &[u8]| {
        let _ = fs::remove(path);
        fs::create(path, fs::Kind::File).expect("test email: fisier");
        fs::write(path, 0, data).expect("test email: scriere");
    };
    put(
        "/etc/email.conf",
        b"# test: the test mail server (an invented account)\nimap = test.cyber.local\nimap_port = 18453\n\
smtp = test.cyber.local\nsmtp_port = 18454\nutilizator = proba@cyber.local\nnume = Proba Cyber\nadresa = 10.0.2.2\n\
parola = /etc/email.parola\n",
    );
    put("/etc/email.parola", b"parola-de-proba\n");
    if fs::kind("/disk/t").is_err() {
        fs::create("/disk/t", fs::Kind::Dir).expect("test email-clic-capcane: dosar");
    }
    put("/disk/t/corp.txt", b"Un fisier.\n");
    put("/disk/t/nota.txt", b"o nota\n");
    for args in [
        &["email", "trimite", "proba@cyber.local", "Cu nota", "/disk/t/corp.txt", "/disk/t/nota.txt"][..],
        &["email", "trimite", "proba@cyber.local", "A cincea", "/disk/t/corp.txt"][..],
        &["email", "trimite", "proba@cyber.local", "A sasea", "/disk/t/corp.txt"][..],
    ] {
        let app = proc::spawn_path("/bin/email", args).expect("test: /bin/email");
        assert!(proc::wait(app) == 0, "test email-clic-capcane: trimite");
    }
    let on_top = |owner: u64, what: &str| {
        let deadline = arch::x86_64::apic::ticks() + 10 * arch::x86_64::apic::HZ;
        while !ui::top_window().is_some_and(|(o, _)| o == owner) {
            assert!(arch::x86_64::apic::ticks() < deadline, "test email-clic-capcane: {}", what);
            sched::sleep_ms(50);
        }
    };
    // `times` quick clicks at (x, y) of the window's contents.
    let click = |app: u64, x: usize, y: usize, times: usize| {
        let (ox, oy) = ui::window_of(app).expect("test email-clic-capcane: fereastra");
        let (cx, cy) = ui::cursor().expect("test: serverul grafic nu merge");
        push_mouse(MouseEvent { dx: ((ox + x) as isize - cx as isize) as i16, dy: ((oy + y) as isize - cy as isize) as i16, buttons: 0 });
        for _ in 0..times {
            push_mouse(MouseEvent { dx: 0, dy: 0, buttons: 1 });
            push_mouse(MouseEvent { dx: 0, dy: 0, buttons: 0 });
            sched::sleep_ms(20);
        }
    };
    // The one program started: stopped, then no second window may come up.
    let opened_once = |app: u64, what: &str| {
        let deadline = arch::x86_64::apic::ticks() + 15 * arch::x86_64::apic::HZ;
        let other = loop {
            if let Some((o, _)) = ui::top_window().filter(|(o, _)| *o != app) {
                break o;
            }
            assert!(arch::x86_64::apic::ticks() < deadline, "test email-clic-capcane: {} nu s-a deschis", what);
            sched::sleep_ms(50);
        };
        sched::sleep_ms(2500);
        assert!(proc::kill(other), "test email-clic-capcane: {}", what);
        sched::sleep_ms(1000);
        on_top(app, "a doua fereastra dupa un singur dublu clic");
        serial_println!("test: email-clic-capcane: {} deschis o data", what);
    };
    // Line `n` of an open letter.
    let line = |n: usize| 40 + 8 + n * 22 + 11;

    let app = proc::spawn_path("/bin/email", &["email"]).expect("test: /bin/email");
    on_top(app, "fereastra nu apare");
    sched::sleep_ms(3000); // the list from the server: 6, 5, 4, 3, 2, 1
    // De la, Catre, Data, Subiect, Atasamente, then [1] nota.txt: line 5, inside the list's third row (136..184).
    assert!((136..184).contains(&line(5)));
    click(app, 100, line(5), 2);
    sched::sleep_ms(4000);
    assert!(ui::top_window().is_some_and(|(o, _)| o == app), "test email-clic-capcane: dublu clic in lista a deschis atasamentul");
    assert!(fs::kind("/disk/email/deschise/nota.txt").is_err(), "test email-clic-capcane: atasament pastrat fara sa fie cerut");
    serial_println!("EMAIL-CLIC-CAPCANE: captura");
    sched::sleep_ms(1500); // the harness saves the screen now
    click(app, 100, line(5), 2);
    opened_once(app, "nota.txt");
    // "Sterge", the same place in the letter and in the list: one letter goes, not two.
    click(app, 836, 20, 2);
    sched::sleep_ms(4000);
    push_key(Key::Escape);
    assert!(proc::wait(app) == 0, "test email-clic-capcane: fereastra nu iese cu 0");
    let app = proc::spawn_path("/bin/email", &["email", "lista"]).expect("test: /bin/email"); // how many are left
    assert!(proc::wait(app) == 0, "test email-clic-capcane: lista");

    let mut eml = alloc::string::String::from("From: ana@exemplu.ro\r\nSubject: Treizeci\r\nMIME-Version: 1.0\r\nContent-Type: multipart/mixed; boundary=\"b\"\r\n\r\n--b\r\nContent-Type: text/plain\r\n\r\nMulte.\r\n");
    for i in 1..=30 {
        eml += &alloc::format!("--b\r\nContent-Type: text/plain\r\nContent-Disposition: attachment; filename=\"f-{:02}.txt\"\r\n\r\nfisierul {}\r\n", i, i);
    }
    eml += "--b--\r\n";
    put("/disk/t/treizeci.eml", eml.as_bytes());
    let app = proc::spawn_path("/bin/email", &["email", "/disk/t/treizeci.eml"]).expect("test: /bin/email");
    on_top(app, "scrisoarea din fisier nu apare");
    sched::sleep_ms(1000);
    // De la, Subiect, Atasamente, then the 30 files: line 2 + n is file n; 25 lines are shown (0..=24).
    click(app, 100, line(25), 1);
    sched::sleep_ms(2000);
    assert!(ui::top_window().is_some_and(|(o, _)| o == app), "test email-clic-capcane: un atasament care nu se vede s-a deschis");
    assert!(fs::kind("/disk/email/deschise/f-23.txt").is_err(), "test email-clic-capcane: f-23.txt pastrat");
    click(app, 100, line(12), 1);
    opened_once(app, "al zecelea atasament");
    assert!(fs::read_all("/disk/email/deschise/f-10.txt").is_ok_and(|d| d.starts_with(b"fisierul 10")), "test email-clic-capcane: f-10.txt");
    push_key(Key::Down); // one line of scroll
    sched::sleep_ms(500);
    click(app, 100, line(12), 1);
    opened_once(app, "al unsprezecelea, dupa derulare");
    assert!(fs::kind("/disk/email/deschise/f-11.txt").is_ok(), "test email-clic-capcane: f-11.txt");
    assert!(proc::kill(app), "test email-clic-capcane: fereastra .eml");
    // Gone for good before the next self-test counts the free memory (test_elf compares it before and after).
    proc::wait(app);
    serial_println!("test: email-clic-capcane OK");
}

/// P6-TUF-110, scenario `email-filtru`: the list filter. At the start (the test server) INBOX has 3 messages, 2 and 3
/// not read, none with a star. The terminal: `email stea 2`, then `email necitite` (3 and 2), `email cu-stea` (2), the
/// archive (all read), a bad number. The window: Ctrl+T = only unread, again = only starred (screenshot), a search
/// inside the filter, Ctrl+T on to all with the search kept, Esc = the whole folder; only unread, 3 opened (read now),
/// Ctrl+L shows 2 alone; Ctrl+T held down changes once; Esc back to all, Esc closes.
#[cfg(feature = "test-email-filtru")]
fn test_email_filter() {
    use drivers::keyboard::{Key, push_key};
    assert!(net::wait_ready(5000), "test: DHCP nu a dat nicio adresa");
    add_test_root();
    let put = |path: &str, data: &[u8]| {
        let _ = fs::remove(path);
        fs::create(path, fs::Kind::File).expect("test email: fisier");
        fs::write(path, 0, data).expect("test email: scriere");
    };
    put(
        "/etc/email.conf",
        b"# test: the test mail server (an invented account)\nimap = test.cyber.local\nimap_port = 18453\n\
smtp = test.cyber.local\nsmtp_port = 18454\nutilizator = proba@cyber.local\nnume = Proba Cyber\nadresa = 10.0.2.2\n\
parola = /etc/email.parola\n",
    );
    put("/etc/email.parola", b"parola-de-proba\n");
    let run = |args: &[&str]| -> i64 {
        let app = proc::spawn_path("/bin/email", args).expect("test: /bin/email");
        let code = proc::wait(app);
        serial_println!("test: email {} -> {}", args[1..].join(" "), code);
        code
    };
    let key = |k: Key, ms: u64| {
        push_key(k);
        sched::sleep_ms(ms);
    };
    assert!(run(&["email", "stea", "2"]) == 0, "test email-filtru: stea 2");
    assert!(run(&["email", "necitite"]) == 0, "test email-filtru: necitite");
    assert!(run(&["email", "cu-stea", "5"]) == 0, "test email-filtru: cu-stea");
    assert!(run(&["email", "dosar", "Arhiv\u{103}", "necitite"]) == 0, "test email-filtru: Arhiva");
    assert!(run(&["email", "necitite", "x"]) == 1, "test email-filtru: numar gresit");
    serial_println!("test: email-filtru: terminal OK");

    let app = proc::spawn_path("/bin/email", &["email"]).expect("test: /bin/email");
    let deadline = arch::x86_64::apic::ticks() + 10 * arch::x86_64::apic::HZ;
    while !ui::top_window().is_some_and(|(o, _)| o == app) {
        assert!(arch::x86_64::apic::ticks() < deadline, "test email-filtru: fereastra nu apare");
        sched::sleep_ms(50);
    }
    sched::sleep_ms(3000); // the list from the server
    key(Key::Ctrl('t'), 3000); // only unread: 3 and 2
    key(Key::Ctrl('t'), 3000); // only starred: 2
    serial_println!("EMAIL-FILTRU: captura");
    sched::sleep_ms(1500); // the harness saves the screen now
    key(Key::Ctrl('f'), 100);
    key(Key::Ctrl('t'), 100); // while typing the search: nothing
    for c in "factur".chars() {
        key(Key::Char(c), 50);
    }
    key(Key::Enter, 3000); // "factur" among the starred: none
    key(Key::Ctrl('t'), 3000); // all again, the search kept: 3
    key(Key::Escape, 3000); // the whole folder
    key(Key::Ctrl('t'), 3000); // only unread
    key(Key::Enter, 4000); // 3 opened: read now
    key(Key::Escape, 300);
    key(Key::Ctrl('l'), 3000); // only 2 is unread now
    for _ in 0..4 {
        key(Key::Ctrl('t'), 50); // held down: one step, to the starred
    }
    sched::sleep_ms(4000);
    key(Key::Escape, 3000); // back to all
    key(Key::Escape, 1000); // closes
    assert!(proc::wait(app) == 0, "test email-filtru: fereastra nu iese cu 0");
    serial_println!("test: email-filtru: fereastra OK");
    assert!(run(&["email", "necitite"]) == 0, "test email-filtru: necitite la sfarsit");
    serial_println!("test: email-filtru OK");
}

/// P6-TUF-103, scenario `email-necitite`: the messages not read yet. At the start (the test server) INBOX has 3 messages,
/// 2 and 3 not read. The window: the list with the marks (screenshot), Enter = read, Ctrl+U back and forth; then the
/// terminal: the `*` of `email lista`, `citeste` marks, `necitita` / `citita` by hand, a message that does not exist.
#[cfg(feature = "test-email-necitite")]
fn test_email_unread() {
    use drivers::keyboard::{Key, push_key};
    assert!(net::wait_ready(5000), "test: DHCP nu a dat nicio adresa");
    add_test_root();
    let put = |path: &str, data: &[u8]| {
        let _ = fs::remove(path);
        fs::create(path, fs::Kind::File).expect("test email: fisier");
        fs::write(path, 0, data).expect("test email: scriere");
    };
    put(
        "/etc/email.conf",
        b"# test: the test mail server (an invented account)\nimap = test.cyber.local\nimap_port = 18453\n\
smtp = test.cyber.local\nsmtp_port = 18454\nutilizator = proba@cyber.local\nnume = Proba Cyber\nadresa = 10.0.2.2\n\
parola = /etc/email.parola\n",
    );
    put("/etc/email.parola", b"parola-de-proba\n");
    let run = |args: &[&str]| -> i64 {
        let app = proc::spawn_path("/bin/email", args).expect("test: /bin/email");
        let code = proc::wait(app);
        serial_println!("test: email {} -> {}", args[1..].join(" "), code);
        code
    };
    let key = |k: Key, ms: u64| {
        push_key(k);
        sched::sleep_ms(ms);
    };
    let app = proc::spawn_path("/bin/email", &["email"]).expect("test: /bin/email");
    let deadline = arch::x86_64::apic::ticks() + 10 * arch::x86_64::apic::HZ;
    while !ui::top_window().is_some_and(|(o, _)| o == app) {
        assert!(arch::x86_64::apic::ticks() < deadline, "test email-necitite: fereastra nu apare");
        sched::sleep_ms(50);
    }
    sched::sleep_ms(3000); // the list from the server
    serial_println!("EMAIL-NECITITE: captura");
    sched::sleep_ms(1500); // the harness saves the screen now
    key(Key::Enter, 100); // 3 (Factură) read
    key(Key::Escape, 100);
    key(Key::Ctrl('u'), 8000); // 3 unread again
    // P6-524: read elsewhere meanwhile (the phone); opened here, its dot goes too, so Ctrl+U makes it unread. Held down
    // (the key repeats), Ctrl+U changes the mark once.
    assert!(run(&["email", "citita", "3"]) == 0, "test email-necitite: citita in alta parte");
    key(Key::Enter, 4000);
    key(Key::Escape, 100);
    for _ in 0..4 {
        key(Key::Ctrl('u'), 50);
    }
    key(Key::Down, 100);
    // In the search box Ctrl+U touches no message.
    key(Key::Ctrl('f'), 100);
    key(Key::Ctrl('u'), 100);
    key(Key::Escape, 100);
    key(Key::Ctrl('u'), 100); // 2 read without opening it
    key(Key::Escape, 3000);
    assert!(proc::wait(app) == 0, "test email-necitite: fereastra nu iese cu 0");
    serial_println!("test: email-necitite: fereastra OK");

    assert!(run(&["email", "lista"]) == 0, "test email-necitite: lista");
    assert!(run(&["email", "lista", "2"]) == 0, "test email-necitite: ultimele 2");
    assert!(run(&["email", "citeste", "3"]) == 0, "test email-necitite: citeste");
    assert!(run(&["email", "necitita", "1"]) == 0, "test email-necitite: necitita");
    assert!(run(&["email", "citita", "9"]) == 1, "test email-necitite: scrisoare care nu exista");
    assert!(run(&["email", "dosar", "Arhiv\u{103}", "lista"]) == 0, "test email-necitite: Arhiva");
    assert!(run(&["email", "lista"]) == 0, "test email-necitite: lista la sfarsit");
    // P6-524: what was read before the look is not announced as new; what was not, is.
    put("/etc/scrisoare.txt", "Text de probă.\n".as_bytes());
    for (n, subject, read) in [("4", "Citită pe telefon", true), ("5", "Chiar nouă", false)] {
        assert!(run(&["email", "trimite", "proba@cyber.local", subject, "/etc/scrisoare.txt"]) == 0, "test email-necitite: trimite");
        assert!(!read || run(&["email", "citita", n]) == 0, "test email-necitite: citita");
        assert!(run(&["email", "noi"]) == 0, "test email-necitite: noi");
    }
    serial_println!("test: email-necitite OK");
}

/// P6-TUF-104, scenario `email-redirectionare`: "reply to all" and forwarding. The test server (`--toti`) has a 4th
/// message, to several people. The window: Enter on 4, Ctrl+A (all of them, without me and without doubles), Ctrl+T;
/// then message 3 (with a PNG) forwarded with Ctrl+G (screenshot: the attachment going along). The terminal:
/// `email redirectioneaza` with and without a text of its own, a message and an address that are not good.
#[cfg(feature = "test-email-redirectionare")]
fn test_email_forward() {
    use drivers::keyboard::{Key, push_key};
    assert!(net::wait_ready(5000), "test: DHCP nu a dat nicio adresa");
    add_test_root();
    let put = |path: &str, data: &[u8]| {
        let _ = fs::remove(path);
        fs::create(path, fs::Kind::File).expect("test email: fisier");
        fs::write(path, 0, data).expect("test email: scriere");
    };
    put(
        "/etc/email.conf",
        b"# test: the test mail server (an invented account)\nimap = test.cyber.local\nimap_port = 18453\n\
smtp = test.cyber.local\nsmtp_port = 18454\nutilizator = proba@cyber.local\nadresa_mea = proba@cyber.local\n\
nume = Proba Cyber\nadresa = 10.0.2.2\nparola = /etc/email.parola\n",
    );
    put("/etc/email.parola", b"parola-de-proba\n");
    put("/etc/email-inainte.txt", "Vezi mai jos factura, te rog.\n".as_bytes());
    let run = |args: &[&str]| -> i64 {
        let app = proc::spawn_path("/bin/email", args).expect("test: /bin/email");
        let code = proc::wait(app);
        serial_println!("test: email {} -> {}", args[1..].join(" "), code);
        code
    };
    let key = |k: Key, ms: u64| {
        push_key(k);
        sched::sleep_ms(ms);
    };
    let app = proc::spawn_path("/bin/email", &["email"]).expect("test: /bin/email");
    let deadline = arch::x86_64::apic::ticks() + 10 * arch::x86_64::apic::HZ;
    while !ui::top_window().is_some_and(|(o, _)| o == app) {
        assert!(arch::x86_64::apic::ticks() < deadline, "test email-redirectionare: fereastra nu apare");
        sched::sleep_ms(50);
    }
    sched::sleep_ms(300);
    // The keys would wait in the window's queue while it talks to the server, but the screenshot must not come before
    // the forward is shown (it did, once, on a busy TUF): each trip to the server gets its own pause.
    key(Key::Enter, 3000); // 4, to several people
    key(Key::Ctrl('a'), 300);
    key(Key::Ctrl('t'), 6000); // the reply goes; the list again, 5 = the reply
    key(Key::Down, 100);
    key(Key::Down, 100);
    key(Key::Enter, 3000); // 3, Factură, with the PNG
    key(Key::Ctrl('g'), 500);
    for ch in "ana@exemplu.ro".chars() {
        key(Key::Char(ch), 30);
    }
    sched::sleep_ms(300);
    serial_println!("EMAIL-REDIRECTIONARE: captura");
    sched::sleep_ms(1500); // the harness saves the screen now
    key(Key::Ctrl('t'), 100);
    key(Key::Escape, 4000);
    assert!(proc::wait(app) == 0, "test email-redirectionare: fereastra nu iese cu 0");
    serial_println!("test: email-redirectionare: fereastra OK");

    assert!(run(&["email", "redirectioneaza", "2", "birou@exemplu.ro"]) == 0, "test email-redirectionare: fara text");
    assert!(run(&["email", "redirectioneaza", "3", "ana@exemplu.ro", "/etc/email-inainte.txt"]) == 0, "test email-redirectionare: cu text");
    assert!(run(&["email", "redirectioneaza", "99", "ana@exemplu.ro"]) == 1, "test email-redirectionare: scrisoare care nu exista");
    assert!(run(&["email", "redirectioneaza", "1", "nu-e-adresa"]) == 1, "test email-redirectionare: adresa gresita");
    assert!(run(&["email", "lista", "3"]) == 0, "test email-redirectionare: lista");
    serial_println!("test: email-redirectionare OK");
}

/// P6-TUF-105, scenario `email-conturi`: a second account (`email-birou.conf`: the same test server, its own name,
/// folder Arhivă, `verifica`). The window: Ctrl+K to it and back (screenshot: its list). The terminal: `email conturi`,
/// `email contul birou ...` (also with `dosar`), names that are not good or not there; each account its own "last look",
/// and the bar's notice stays until both accounts that it speaks for were looked at.
#[cfg(feature = "test-email-conturi")]
fn test_email_accounts() {
    use drivers::keyboard::{Key, push_key};
    assert!(net::wait_ready(5000), "test: DHCP nu a dat nicio adresa");
    add_test_root();
    let put = |path: &str, data: &[u8]| {
        let _ = fs::remove(path);
        fs::create(path, fs::Kind::File).expect("test email: fisier");
        fs::write(path, 0, data).expect("test email: scriere");
    };
    let common = "imap = test.cyber.local\nimap_port = 18453\nsmtp = test.cyber.local\nsmtp_port = 18454\n\
utilizator = proba@cyber.local\nadresa = 10.0.2.2\nparola = /etc/email.parola\n";
    put("/etc/email.conf", alloc::format!("# test: the test mail server (an invented account)\n{}nume = Proba Cyber\n", common).as_bytes());
    put("/etc/email-birou.conf", alloc::format!("# test: the same server, another account\n{}nume = Birou\ndosar = Arhiv\u{103}\nverifica = 5\n", common.replace("/etc/email.parola", "/etc/email-birou.parola")).as_bytes());
    // P6-528: an account written wrong (no servers), after `birou`: Ctrl+K says so and goes on to the main one.
    put("/etc/email-casa.conf", b"utilizator = casa@cyber.local\n");
    put("/etc/email-birou.parola", b"parola-de-proba\n");
    put("/etc/email.parola", b"parola-de-proba\n");
    put("/etc/email-text.txt", b"O scrisoare de la al doilea cont.\n");
    let run = |args: &[&str]| -> i64 {
        let app = proc::spawn_path("/bin/email", args).expect("test: /bin/email");
        let code = proc::wait(app);
        serial_println!("test: email {} -> {}", args[1..].join(" "), code);
        code
    };
    let key = |k: Key, ms: u64| {
        push_key(k);
        sched::sleep_ms(ms);
    };
    let app = proc::spawn_path("/bin/email", &["email"]).expect("test: /bin/email");
    let deadline = arch::x86_64::apic::ticks() + 10 * arch::x86_64::apic::HZ;
    while !ui::top_window().is_some_and(|(o, _)| o == app) {
        assert!(arch::x86_64::apic::ticks() < deadline, "test email-conturi: fereastra nu apare");
        sched::sleep_ms(50);
    }
    sched::sleep_ms(3000); // INBOX of the main account
    key(Key::Ctrl('k'), 3000); // the account `birou`, its folder Arhivă
    serial_println!("EMAIL-CONTURI: captura");
    sched::sleep_ms(1500); // the harness saves the screen now
    key(Key::Ctrl('k'), 1000); // `casa`, which cannot be used
    key(Key::Ctrl('k'), 3000); // the main one again
    key(Key::Escape, 500);
    assert!(proc::wait(app) == 0, "test email-conturi: fereastra nu iese cu 0");
    serial_println!("test: email-conturi: fereastra OK");

    let notice = || alloc::string::String::from_utf8_lossy(&fs::read_all("/disk/email/veste.txt").unwrap_or_default()).into_owned();
    assert!(run(&["email", "conturi"]) == 0, "test email-conturi: conturi");
    assert!(run(&["email", "contul", "birou", "lista"]) == 0, "test email-conturi: lista birou");
    assert!(run(&["email", "contul", "birou", "dosar", "INBOX", "lista"]) == 0, "test email-conturi: contul + dosar");
    assert!(run(&["email", "contul", "nimeni", "lista"]) == 1, "test email-conturi: cont care nu exista");
    assert!(run(&["email", "contul", "Rau!", "lista"]) == 1, "test email-conturi: nume gresit");
    assert!(run(&["email", "contul", "birou", "trimite", "proba@cyber.local", "Salut de la birou", "/etc/email-text.txt"]) == 0, "test email-conturi: trimite");
    // P6-528: the second account's password is hidden like the first one's: from other programs and in the reports.
    let cat = proc::spawn_path("/bin/cat", &["cat", "/etc/email-birou.parola"]).expect("test: /bin/cat");
    assert!(proc::wait(cat) != 0, "test email-conturi: alt program citeste parola");
    put("/etc/email-casa.parola", b"alta-parola-secreta\n");
    assert!(!shell::raport::hide_secrets("x alta-parola-secreta y", &shell::raport::secrets()).contains("alta-parola"), "test email-conturi: parola in raport");
    serial_println!("test: email-conturi: parolele ascunse");

    // Each account counts its own messages; the text speaks of the last one found.
    let line4 = || alloc::string::String::from(notice().lines().nth(3).unwrap_or(""));
    assert!(run(&["email", "noi"]) == 0, "test email-conturi: noi");
    assert!(run(&["email", "contul", "birou", "noi"]) == 0, "test email-conturi: noi birou");
    assert!(notice().starts_with("(birou) scrisoare noua de la Birou: Salut de la birou\n") && line4() == "-:1 birou:1", "test email-conturi: vestea: {}", notice());
    assert!(run(&["email", "lista", "1"]) == 0, "test email-conturi: lista principal");
    assert!(notice().starts_with("(birou) scrisoare noua") && line4() == "birou:1", "test email-conturi: vestea a plecat prea devreme: {}", notice());
    serial_println!("test: vestea ramane pentru birou");
    assert!(run(&["email", "contul", "birou", "dosar", "INBOX", "lista", "1"]) == 0, "test email-conturi: lista birou INBOX");
    assert!(fs::read_all("/disk/email/veste.txt").is_err(), "test email-conturi: vestea a ramas: {}", notice());
    // The other order: the text spoke of the main account; once that is looked at, it speaks of `birou`.
    let long = "\u{218}edin\u{21b}a de m\u{e2}ine \u{219}i m\u{e2}nc\u{103}rurile a\u{219}teptate \u{ee}n sal\u{103}, la etajul \u{ee}nt\u{e2}i, cu to\u{21b}i";
    assert!(run(&["email", "trimite", "proba@cyber.local", long, "/etc/email-text.txt"]) == 0, "test email-conturi: trimite lung");
    assert!(run(&["email", "contul", "birou", "noi"]) == 0 && run(&["email", "noi"]) == 0, "test email-conturi: noi, invers");
    assert!(notice().starts_with("scrisoare noua de la Proba Cyber: ") && line4() == "birou:1 -:1", "test email-conturi: vestea, invers: {}", notice());
    assert!(run(&["email", "lista", "1"]) == 0, "test email-conturi: lista principal, invers");
    assert!(notice().starts_with("(birou) o scrisoare noua\n") && line4() == "birou:1", "test email-conturi: vestea lui birou: {}", notice());
    assert!(run(&["email", "trimite", "proba@cyber.local", long, "/etc/email-text.txt"]) == 0, "test email-conturi: trimite lung 2");
    assert!(run(&["email", "noi"]) == 0 && run(&["email", "contul", "birou", "noi"]) == 0, "test email-conturi: noi 2");
    let n = notice();
    let first = n.lines().next().unwrap_or("");
    assert!(first.starts_with("(birou) 2 scrisori noi, ultima de la Proba Cyber: ") && first.len() <= 90 && line4() == "-:1 birou:2", "test email-conturi: vestea lunga: {}", n);
    serial_println!("test: email-conturi: vestea OK");

    // A click on it opens the window on `birou` (its INBOX now); the notice stays for the main account.
    put("/etc/email-birou.conf", alloc::format!("{}nume = Birou\n", common.replace("/etc/email.parola", "/etc/email-birou.parola")).as_bytes());
    let desk = proc::spawn_path("/bin/desktop", &["desktop"]).expect("test: /bin/desktop");
    sched::sleep_ms(2500);
    let (_, h) = ui::screen_size().expect("test: fara ecran");
    let (cx, cy) = ui::cursor().expect("test: serverul grafic nu merge");
    input::push_mouse(input::MouseEvent { dx: (450 - cx as isize) as i16, dy: ((h - 16) as isize - cy as isize) as i16, buttons: 0 });
    input::push_mouse(input::MouseEvent { dx: 0, dy: 0, buttons: 1 });
    input::push_mouse(input::MouseEvent { dx: 0, dy: 0, buttons: 0 });
    let deadline = arch::x86_64::apic::ticks() + 30 * arch::x86_64::apic::HZ;
    while line4() != "" || !notice().starts_with("o scrisoare noua\n") {
        assert!(arch::x86_64::apic::ticks() < deadline, "test email-conturi: vestea dupa clic: {}", notice());
        sched::sleep_ms(100);
    }
    sched::sleep_ms(1500); // the window's list
    if let Some((app, _)) = ui::top_window().filter(|(o, _)| *o != desk) {
        push_key(Key::Escape);
        proc::wait(app);
    }
    proc::kill(desk);
    proc::wait(desk);
    serial_println!("test: email-conturi: clicul pe veste OK");

    // The watch looks at `birou` even when the main account cannot be read.
    let _ = fs::remove("/etc/email.conf");
    let _ = fs::remove("/disk/email/veste.txt");
    assert!(run(&["email", "contul", "birou", "trimite", "proba@cyber.local", "Doar birou", "/etc/email-text.txt"]) == 0, "test email-conturi: trimite 3");
    let watch = proc::spawn_path("/bin/email", &["email", "veghe", "5"]).expect("test: email veghe");
    let deadline = arch::x86_64::apic::ticks() + 30 * arch::x86_64::apic::HZ;
    while !notice().starts_with("(birou) scrisoare noua de la Birou: Doar birou\n") {
        assert!(arch::x86_64::apic::ticks() < deadline, "test email-conturi: veghea fara contul principal: {}", notice());
        sched::sleep_ms(100);
    }
    proc::kill(watch);
    proc::wait(watch);
    serial_println!("test: email-conturi OK");
}

/// P6-TUF-106, scenario `email-agenda`: the address book. The terminal: an empty book, letters that fill it (a name that
/// comes later is kept, my own address is left out), `adrese adauga` (a bad address refused), the list, a search without
/// the Romanian marks. The window: Ctrl+N, "s" in "Catre" drops down three people (screenshot), Down + Tab takes the
/// second, "an" + Enter one more, the letter goes; the book has them first.
#[cfg(feature = "test-email-agenda")]
fn test_email_book() {
    use drivers::keyboard::{Key, push_key};
    assert!(net::wait_ready(5000), "test: DHCP nu a dat nicio adresa");
    add_test_root();
    let put = |path: &str, data: &[u8]| {
        let _ = fs::remove(path);
        fs::create(path, fs::Kind::File).expect("test email: fisier");
        fs::write(path, 0, data).expect("test email: scriere");
    };
    put(
        "/etc/email.conf",
        b"# test: the test mail server (an invented account)\nimap = test.cyber.local\nimap_port = 18453\n\
smtp = test.cyber.local\nsmtp_port = 18454\nutilizator = proba@cyber.local\nadresa_mea = proba@cyber.local\n\
nume = Proba Cyber\nadresa = 10.0.2.2\nparola = /etc/email.parola\n",
    );
    put("/etc/email.parola", b"parola-de-proba\n");
    put("/etc/email-text.txt", b"Text de proba.\n");
    let run = |args: &[&str]| -> i64 {
        let app = proc::spawn_path("/bin/email", args).expect("test: /bin/email");
        let code = proc::wait(app);
        serial_println!("test: email {} -> {}", args[1..].join(" "), code);
        code
    };
    let book = || alloc::string::String::from_utf8_lossy(&fs::read_all("/disk/email/adrese.txt").unwrap_or_default()).into_owned();
    assert!(run(&["email", "adrese"]) == 0, "test email-agenda: agenda goala");
    assert!(run(&["email", "trimite", "Ana Pop <ana@exemplu.ro>, ion@exemplu.ro, proba@cyber.local", "Prima", "/etc/email-text.txt"]) == 0, "test email-agenda: trimite");
    assert!(book() == "Ana Pop <ana@exemplu.ro>\nion@exemplu.ro\n", "test email-agenda: dupa prima: {}", book());
    assert!(run(&["email", "trimite", "Ion Ionescu <ion@exemplu.ro>", "A doua", "/etc/email-text.txt"]) == 0, "test email-agenda: trimite 2");
    assert!(run(&["email", "trimite", "ana@exemplu.ro", "A treia", "/etc/email-text.txt"]) == 0, "test email-agenda: trimite 3");
    assert!(book() == "Ana Pop <ana@exemplu.ro>\nIon Ionescu <ion@exemplu.ro>\n", "test email-agenda: numele: {}", book());
    assert!(run(&["email", "adrese", "adauga", "\u{218}tefan \u{21a}\u{103}ran <stefan@exemplu.ro>, Simona Stan <simona@exemplu.ro>, Sorin <sorin@exemplu.ro>"]) == 0, "test email-agenda: adauga");
    assert!(run(&["email", "adrese", "adauga", "nu-e-adresa"]) == 1, "test email-agenda: adresa gresita");
    assert!(run(&["email", "adrese"]) == 0, "test email-agenda: lista");
    assert!(run(&["email", "adrese", "taran"]) == 0, "test email-agenda: cautare fara diacritice");
    assert!(run(&["email", "adrese", "zzz"]) == 1, "test email-agenda: nimic gasit");
    // P6-531: a name with one quote only would swallow the next address: kept bare.
    assert!(run(&["email", "adrese", "adauga", "\"Radu <radu@exemplu.ro>"]) == 0, "test email-agenda: ghilimele");
    assert!(book().starts_with("radu@exemplu.ro\n"), "test email-agenda: ghilimele: {}", book());
    // A book that cannot be read is not written over.
    let good = book();
    let file = "/disk/email/adrese.txt";
    let big = good.repeat((1 << 20) / good.len() + 2);
    put(file, big.as_bytes());
    assert!(run(&["email", "adrese", "adauga", "nou@exemplu.ro"]) == 1, "test email-agenda: agenda necitita");
    assert!(book() == big, "test email-agenda: agenda necitita a fost rescrisa");
    // The power went between removing the old file and renaming the new one; two addresses on a line edited by hand.
    fs::remove(file).expect("test email-agenda: sters");
    put("/disk/email/adrese.txt.nou", (good + "Vlad <vlad@exemplu.ro>, Dan <dan@exemplu.roma>\n").as_bytes());
    assert!(run(&["email", "adrese", "adauga", "Radu <radu@exemplu.ro>"]) == 0, "test email-agenda: dupa pana");
    assert!(
        book().starts_with("Radu <radu@exemplu.ro>\n") && book().ends_with("\nVlad <vlad@exemplu.ro>\nDan <dan@exemplu.roma>\n") && book().lines().count() == 8,
        "test email-agenda: dupa pana: {}",
        book()
    );
    serial_println!("test: email-agenda: terminal OK");

    let key = |k: Key, ms: u64| {
        push_key(k);
        sched::sleep_ms(ms);
    };
    let typed = |s: &str| {
        for ch in s.chars() {
            push_key(Key::Char(ch));
            sched::sleep_ms(40);
        }
        sched::sleep_ms(200);
    };
    let app = proc::spawn_path("/bin/email", &["email"]).expect("test: /bin/email");
    let deadline = arch::x86_64::apic::ticks() + 10 * arch::x86_64::apic::HZ;
    while !ui::top_window().is_some_and(|(o, _)| o == app) {
        assert!(arch::x86_64::apic::ticks() < deadline, "test email-agenda: fereastra nu apare");
        sched::sleep_ms(50);
    }
    sched::sleep_ms(3000); // the list
    key(Key::Ctrl('n'), 300);
    typed("s"); // Ștefan Țăran, Simona Stan, Sorin
    key(Key::Down, 200);
    serial_println!("EMAIL-AGENDA: captura");
    sched::sleep_ms(1500); // the harness saves the screen now
    key(Key::Tab, 200); // Simona Stan
    typed("an");
    key(Key::Enter, 200); // Ana Pop
    typed("i");
    key(Key::Escape, 200); // hides the list: not a give-up
    key(Key::Backspace, 200);
    // P6-531: a click on the second row of the list (Simona is in the field already: Ștefan, Sorin).
    typed("s");
    let (_, (ox, oy)) = ui::top_window().expect("test email-agenda: fereastra");
    let (cx, cy) = ui::cursor().expect("test email-agenda: cursorul");
    let (x, y) = (ox + 300, oy + 76 + 26 + 12);
    input::push_mouse(input::MouseEvent { dx: (x as isize - cx as isize) as i16, dy: (y as isize - cy as isize) as i16, buttons: 0 });
    input::push_mouse(input::MouseEvent { dx: 0, dy: 0, buttons: 1 });
    input::push_mouse(input::MouseEvent { dx: 0, dy: 0, buttons: 0 });
    sched::sleep_ms(300);
    // A whole address that another one in the book begins with: Tab leaves it alone and goes to the subject.
    typed("dan@exemplu.ro");
    key(Key::Tab, 100);
    typed("Din agenda");
    key(Key::Tab, 100);
    key(Key::Tab, 100);
    typed("Salut");
    key(Key::Ctrl('t'), 6000);
    key(Key::Escape, 500);
    assert!(proc::wait(app) == 0, "test email-agenda: fereastra nu iese cu 0");
    assert!(book().starts_with("Simona Stan <simona@exemplu.ro>\nAna Pop <ana@exemplu.ro>\nSorin <sorin@exemplu.ro>\ndan@exemplu.ro\n"), "test email-agenda: dupa fereastra: {}", book());
    serial_println!("test: email-agenda OK");
}

/// P6-TUF-107, scenario `email-ciorne`: drafts written again. A draft written by hand (only text) is there already; the
/// window keeps two more with Esc Esc, Ctrl+O lists the three, newest first (screenshot). One is opened and sent (its file
/// goes to ciorne/trimise), the hand one is opened and kept again (the old file goes to ciorne/vechi), an answer kept as a
/// draft stays an answer ("Raspuns la:") and goes. The terminal: `email ciorne`.
#[cfg(feature = "test-email-ciorne")]
fn test_email_drafts() {
    use drivers::keyboard::{Key, push_key};
    assert!(net::wait_ready(5000), "test: DHCP nu a dat nicio adresa");
    add_test_root();
    let put = |path: &str, data: &[u8]| {
        let _ = fs::remove(path);
        fs::create(path, fs::Kind::File).expect("test email: fisier");
        fs::write(path, 0, data).expect("test email: scriere");
    };
    put(
        "/etc/email.conf",
        b"# test: the test mail server (an invented account)\nimap = test.cyber.local\nimap_port = 18453\n\
smtp = test.cyber.local\nsmtp_port = 18454\nutilizator = proba@cyber.local\nadresa_mea = proba@cyber.local\n\
nume = Proba Cyber\nadresa = 10.0.2.2\nparola = /etc/email.parola\n",
    );
    put("/etc/email.parola", b"parola-de-proba\n");
    let _ = fs::create("/disk/email", fs::Kind::Dir);
    let _ = fs::create("/disk/email/ciorne", fs::Kind::Dir);
    put("/disk/email/ciorne/ciorna-005.txt", b"Doar text\nscris de mana\n");
    let read = |p: &str| alloc::string::String::from_utf8_lossy(&fs::read_all(p).unwrap_or_default()).into_owned();
    let key = |k: Key, ms: u64| {
        push_key(k);
        sched::sleep_ms(ms);
    };
    let typed = |s: &str| {
        for ch in s.chars() {
            push_key(Key::Char(ch));
            sched::sleep_ms(30);
        }
        sched::sleep_ms(200);
    };
    let app = proc::spawn_path("/bin/email", &["email"]).expect("test: /bin/email");
    let deadline = arch::x86_64::apic::ticks() + 10 * arch::x86_64::apic::HZ;
    while !ui::top_window().is_some_and(|(o, _)| o == app) {
        assert!(arch::x86_64::apic::ticks() < deadline, "test email-ciorne: fereastra nu apare");
        sched::sleep_ms(50);
    }
    sched::sleep_ms(3000); // the list
    key(Key::Ctrl('n'), 300);
    typed("ana@exemplu.ro");
    key(Key::Tab, 100);
    typed("Ciorna unu");
    key(Key::Tab, 100);
    key(Key::Tab, 100);
    typed("Primul rand");
    key(Key::Escape, 200);
    key(Key::Escape, 800); // ciorna-006
    key(Key::Ctrl('n'), 300);
    key(Key::Tab, 100);
    typed("Ciorna doi");
    key(Key::Escape, 200);
    key(Key::Escape, 800); // ciorna-007
    key(Key::Ctrl('o'), 800); // 007, 006, 005
    serial_println!("EMAIL-CIORNE: captura");
    sched::sleep_ms(1500); // the harness saves the screen now
    key(Key::Down, 200);
    key(Key::Enter, 500); // 006, the cursor at the end of the text
    typed("!");
    key(Key::Ctrl('t'), 6000);
    assert!(read("/disk/email/ciorne/trimise/ciorna-006.txt").ends_with("\nPrimul rand\n"), "test email-ciorne: trimisa: {}", read("/disk/email/ciorne/trimise/ciorna-006.txt"));
    key(Key::Ctrl('o'), 800); // 007, 005
    key(Key::Down, 200);
    key(Key::Enter, 500); // the hand-written one
    key(Key::Escape, 500); // nothing written: one Esc, and it stays where it is (P6-532)
    assert!(fs::read_all("/disk/email/ciorne/ciorna-005.txt").is_ok() && fs::read_all("/disk/email/ciorne/ciorna-008.txt").is_err(), "test email-ciorne: neschimbata");
    key(Key::Ctrl('o'), 800);
    key(Key::Down, 200);
    key(Key::Enter, 500);
    for _ in 0..3 {
        key(Key::Tab, 100); // no address in it: the cursor waits in "Catre"
    }
    typed(".");
    key(Key::Escape, 200);
    key(Key::Escape, 800); // kept again as 008, the old one in vechi
    assert!(read("/disk/email/ciorne/ciorna-008.txt") == "Catre: \nSubiect: \nAtasamente: \n\nDoar text\nscris de mana.\n", "test email-ciorne: 008: {}", read("/disk/email/ciorne/ciorna-008.txt"));
    assert!(fs::read_all("/disk/email/ciorne/vechi/ciorna-005.txt").is_ok(), "test email-ciorne: vechi");
    key(Key::Enter, 3000); // the newest letter
    key(Key::Ctrl('r'), 300);
    key(Key::Escape, 200);
    key(Key::Escape, 800); // the answer, kept: 009
    assert!(read("/disk/email/ciorne/ciorna-009.txt").contains("\nRaspuns la: <"), "test email-ciorne: raspuns: {}", read("/disk/email/ciorne/ciorna-009.txt"));
    key(Key::Escape, 300); // the message, back to the list
    key(Key::Ctrl('o'), 800);
    key(Key::Enter, 500); // 009
    key(Key::Ctrl('t'), 6000);
    key(Key::Escape, 500);
    assert!(proc::wait(app) == 0, "test email-ciorne: fereastra nu iese cu 0");
    serial_println!("test: email-ciorne: fereastra OK");
    let app = proc::spawn_path("/bin/email", &["email", "ciorne"]).expect("test: /bin/email");
    assert!(proc::wait(app) == 0, "test email-ciorne: email ciorne");
    serial_println!("test: email-ciorne OK");
}

/// P6-TUF-108, scenario `email-semnatura`: the signature of the account (`semnatura = ...`, `\n` = a new line). The
/// terminal: `email cont` shows it, `email trimite` signs the text (a text signed already is not signed again). The
/// window: a new letter, an answer and a forward start with the signature block (`-- `, then the lines), each kept as a
/// draft so the text can be checked; the new letter goes from its draft without a second signature. Then the signature
/// from a file, and a file that is missing: said, and the letter is still written.
#[cfg(feature = "test-email-semnatura")]
fn test_email_signature() {
    use drivers::keyboard::{Key, push_key};
    assert!(net::wait_ready(5000), "test: DHCP nu a dat nicio adresa");
    add_test_root();
    let put = |path: &str, data: &[u8]| {
        let _ = fs::remove(path);
        fs::create(path, fs::Kind::File).expect("test email: fisier");
        fs::write(path, 0, data).expect("test email: scriere");
    };
    let conf = |sig: &str| {
        alloc::format!(
            "# test: the test mail server (an invented account)\nimap = test.cyber.local\nimap_port = 18453\n\
smtp = test.cyber.local\nsmtp_port = 18454\nutilizator = proba@cyber.local\nadresa_mea = proba@cyber.local\n\
nume = Proba Cyber\nadresa = 10.0.2.2\nparola = /etc/email.parola\nsemnatura = {}\n",
            sig
        )
    };
    put("/etc/email.conf", conf("Proba Cyber\\nBiroul de probe").as_bytes());
    put("/etc/email.parola", b"parola-de-proba\n");
    let _ = fs::create("/disk/email", fs::Kind::Dir);
    let read = |p: &str| alloc::string::String::from_utf8_lossy(&fs::read_all(p).unwrap_or_default()).into_owned();
    let run = |args: &[&str]| {
        let p = proc::spawn_path("/bin/email", args).expect("test: /bin/email");
        let code = proc::wait(p);
        serial_println!("test: {} -> {}", args[1..].join(" "), code);
        code
    };
    assert!(run(&["email", "cont"]) == 0, "test email-semnatura: cont");
    put("/disk/t1.txt", b"Salut din terminal\n");
    assert!(run(&["email", "trimite", "proba@cyber.local", "Semnat", "/disk/t1.txt"]) == 0, "test email-semnatura: trimite");
    put("/disk/t2.txt", b"Deja semnat\n\n-- \nAlta semnatura\n");
    assert!(run(&["email", "trimite", "proba@cyber.local", "Deja", "/disk/t2.txt"]) == 0, "test email-semnatura: trimite 2");
    assert!(run(&["email", "lista"]) == 0, "test email-semnatura: lista");
    assert!(run(&["email", "citeste", "4"]) == 0, "test email-semnatura: citeste 4");
    assert!(run(&["email", "citeste", "5"]) == 0, "test email-semnatura: citeste 5");
    serial_println!("test: email-semnatura: terminal OK");

    let key = |k: Key, ms: u64| {
        push_key(k);
        sched::sleep_ms(ms);
    };
    let typed = |s: &str| {
        for ch in s.chars() {
            push_key(Key::Char(ch));
            sched::sleep_ms(30);
        }
        sched::sleep_ms(200);
    };
    let open_window = || {
        let app = proc::spawn_path("/bin/email", &["email"]).expect("test: /bin/email");
        let deadline = arch::x86_64::apic::ticks() + 10 * arch::x86_64::apic::HZ;
        while !ui::top_window().is_some_and(|(o, _)| o == app) {
            assert!(arch::x86_64::apic::ticks() < deadline, "test email-semnatura: fereastra nu apare");
            sched::sleep_ms(50);
        }
        sched::sleep_ms(3000); // the list
        app
    };
    let sig = "\n-- \nProba Cyber\nBiroul de probe\n";
    let app = open_window();
    key(Key::Ctrl('n'), 300);
    typed("ana@exemplu.ro");
    key(Key::Tab, 100);
    typed("Cu semnatura");
    key(Key::Tab, 100);
    key(Key::Tab, 100);
    typed("Buna ziua");
    serial_println!("EMAIL-SEMNATURA: captura");
    sched::sleep_ms(1500); // the harness saves the screen now
    key(Key::Escape, 200);
    key(Key::Escape, 800); // ciorna-001
    let d1 = read("/disk/email/ciorne/ciorna-001.txt");
    assert!(d1.ends_with(&alloc::format!("\n\nBuna ziua\n{}", sig)), "test email-semnatura: scrisoare noua: {:?}", d1);
    key(Key::Enter, 3000); // the newest letter
    key(Key::Ctrl('r'), 300);
    typed("Multumesc");
    key(Key::Escape, 200);
    key(Key::Escape, 800); // ciorna-002
    let d2 = read("/disk/email/ciorne/ciorna-002.txt");
    assert!(d2.contains(&alloc::format!("\n\nMultumesc\n{}\n", sig)) && d2.contains(" a scris:\n> "), "test email-semnatura: raspuns: {:?}", d2);
    key(Key::Ctrl('g'), 300);
    typed("ana@exemplu.ro");
    key(Key::Escape, 200);
    key(Key::Escape, 800); // ciorna-003
    let d3 = read("/disk/email/ciorne/ciorna-003.txt");
    assert!(d3.contains(&alloc::format!("\n\n{}\n---------- Scrisoare redirectionata", sig)), "test email-semnatura: redirectionare: {:?}", d3);
    key(Key::Escape, 300); // the message, back to the list
    key(Key::Ctrl('o'), 800); // 003, 002, 001
    key(Key::Down, 200);
    key(Key::Down, 200);
    key(Key::Enter, 500); // 001
    key(Key::Ctrl('t'), 6000);
    let sent = read("/disk/email/ciorne/trimise/ciorna-001.txt");
    assert!(sent == d1, "test email-semnatura: trimisa: {:?}", sent);
    key(Key::Escape, 500);
    assert!(proc::wait(app) == 0, "test email-semnatura: fereastra nu iese cu 0");
    serial_println!("test: email-semnatura: fereastra OK");

    // From a file; then a file that is missing.
    put("/disk/semnatura.txt", "Ștefan Țăran\r\nTel. 0000\r\n\r\n".as_bytes());
    put("/etc/email.conf", conf("/disk/semnatura.txt").as_bytes());
    assert!(run(&["email", "cont"]) == 0, "test email-semnatura: cont din fisier");
    put("/etc/email.conf", conf("/disk/nu-exista.txt").as_bytes());
    assert!(run(&["email", "trimite", "proba@cyber.local", "Fara", "/disk/t1.txt"]) == 1, "test email-semnatura: fara fisier");
    let app = open_window();
    key(Key::Ctrl('n'), 300);
    typed("ana@exemplu.ro");
    key(Key::Escape, 200);
    key(Key::Escape, 800); // ciorna-004, no signature
    let d4 = read("/disk/email/ciorne/ciorna-004.txt");
    assert!(d4 == "Catre: ana@exemplu.ro\nSubiect: \nAtasamente: \n\n\n", "test email-semnatura: fara semnatura: {:?}", d4);
    key(Key::Escape, 500);
    assert!(proc::wait(app) == 0, "test email-semnatura: a doua fereastra");
    serial_println!("test: email-semnatura OK");
}

/// P6-532, scenario `email-ciorne-cont`: what a draft must not lose or get wrong when it is written again. An answer to a
/// letter whose subject hides line breaks ("Catre: ...", "Cont: ...") stays one line and goes to nobody else; a forward
/// keeps saying, each time, which attachments are no longer there (screenshot); the writing goes on above the signature;
/// a new letter left untouched keeps no draft; Ctrl+N does not throw away a letter begun; a draft of the second account
/// goes from that account. The terminal: a text signed in Windows (`\r\n`) is not signed twice.
#[cfg(feature = "test-email-ciorne-cont")]
fn test_email_drafts_kept() {
    use drivers::keyboard::{Key, push_key};
    assert!(net::wait_ready(5000), "test: DHCP nu a dat nicio adresa");
    add_test_root();
    let put = |path: &str, data: &[u8]| {
        let _ = fs::remove(path);
        fs::create(path, fs::Kind::File).expect("test email: fisier");
        fs::write(path, 0, data).expect("test email: scriere");
    };
    let common = "imap = test.cyber.local\nimap_port = 18453\nsmtp = test.cyber.local\nsmtp_port = 18454\n\
utilizator = proba@cyber.local\nadresa_mea = proba@cyber.local\nadresa = 10.0.2.2\nparola = /etc/email.parola\n";
    put("/etc/email.conf", alloc::format!("# test: the test mail server (an invented account)\n{}nume = Proba Cyber\nsemnatura = /disk/semnatura.txt\n", common).as_bytes());
    put("/etc/email-birou.conf", alloc::format!("{}nume = Birou\n", common).as_bytes());
    put("/etc/email.parola", b"parola-de-proba\n");
    put("/disk/semnatura.txt", "\u{feff}-- \r\nProba Cyber\r\n".as_bytes()); // as Notepad may write it, with its own "-- "
    put(
        "/disk/rea.eml",
        b"From: Ana Pop <ana@exemplu.ro>\r\nTo: proba@cyber.local\r\n\
Subject: =?utf-8?Q?Buna=0ACatre:_rau@exemplu.ro=0ACont:_birou?=\r\nMessage-ID: <x1@exemplu.ro>\r\nMIME-Version: 1.0\r\n\
Content-Type: multipart/mixed; boundary=\"b1\"\r\n\r\n--b1\r\nContent-Type: text/plain\r\n\r\nSalut\r\n\
--b1\r\nContent-Type: text/plain; name=\"nota.txt\"\r\nContent-Disposition: attachment; filename=\"nota.txt\"\r\n\r\nabc\r\n--b1--\r\n",
    );
    let _ = fs::create("/disk/email", fs::Kind::Dir);
    let read = |p: &str| alloc::string::String::from_utf8_lossy(&fs::read_all(p).unwrap_or_default()).into_owned();
    let key = |k: Key, ms: u64| {
        push_key(k);
        sched::sleep_ms(ms);
    };
    let typed = |s: &str| {
        for ch in s.chars() {
            push_key(Key::Char(ch));
            sched::sleep_ms(30);
        }
        sched::sleep_ms(200);
    };
    let open_window = |args: &[&str]| {
        let app = proc::spawn_path("/bin/email", args).expect("test: /bin/email");
        let deadline = arch::x86_64::apic::ticks() + 10 * arch::x86_64::apic::HZ;
        while !ui::top_window().is_some_and(|(o, _)| o == app) {
            assert!(arch::x86_64::apic::ticks() < deadline, "test email-ciorne-cont: fereastra nu apare");
            sched::sleep_ms(50);
        }
        app
    };

    // The saved letter with the hostile subject: an answer, then a forward, both kept.
    let app = open_window(&["email", "/disk/rea.eml"]);
    sched::sleep_ms(1000);
    key(Key::Ctrl('r'), 300);
    typed("Da");
    key(Key::Escape, 200);
    key(Key::Escape, 800); // ciorna-001
    let d1 = read("/disk/email/ciorne/ciorna-001.txt");
    let head = "Catre: Ana Pop <ana@exemplu.ro>\nSubiect: Re: Buna Catre: rau@exemplu.ro Cont: birou\nAtasamente: \nRaspuns la: <x1@exemplu.ro>\n\nDa\n\n-- \nProba Cyber\n\n";
    assert!(d1.starts_with(head), "test email-ciorne-cont: raspuns: {:?}", d1);
    key(Key::Ctrl('g'), 300);
    typed("ion@exemplu.ro");
    key(Key::Escape, 200);
    key(Key::Escape, 800); // ciorna-002
    key(Key::Escape, 500); // a letter from a file: Esc closes the window
    assert!(proc::wait(app) == 0, "test email-ciorne-cont: fereastra fisierului");
    let lost = "\nRamase doar in scrisoarea redirectionata: nota.txt\n\n";
    assert!(read("/disk/email/ciorne/ciorna-002.txt").contains(lost), "test email-ciorne-cont: redirectionare: {:?}", read("/disk/email/ciorne/ciorna-002.txt"));

    let app = open_window(&["email"]);
    sched::sleep_ms(3000); // the list
    key(Key::Ctrl('n'), 300);
    key(Key::Escape, 500); // only the signature in it: one Esc, no draft
    key(Key::Ctrl('o'), 800); // 002, 001
    key(Key::Enter, 500); // 002
    typed("Vezi");
    serial_println!("EMAIL-CIORNE-CONT: captura");
    sched::sleep_ms(1500); // the harness saves the screen now
    key(Key::Escape, 200);
    key(Key::Escape, 800); // ciorna-003
    let d3 = read("/disk/email/ciorne/ciorna-003.txt");
    assert!(d3.contains(&alloc::format!("{}Vezi\n-- \nProba Cyber\n", lost)), "test email-ciorne-cont: nota si locul scrisului: {:?}", d3);
    serial_println!("test: email-ciorne-cont: ciornele OK");

    key(Key::Ctrl('k'), 3500); // birou
    key(Key::Ctrl('n'), 300);
    typed("dan@exemplu.ro");
    key(Key::Ctrl('n'), 300); // refused: a letter is begun
    key(Key::Escape, 200);
    key(Key::Escape, 800); // ciorna-004
    let d4 = read("/disk/email/ciorne/ciorna-004.txt");
    assert!(d4 == "Catre: dan@exemplu.ro\nSubiect: \nAtasamente: \nCont: birou\n\n\n", "test email-ciorne-cont: contul: {:?}", d4);
    key(Key::Ctrl('k'), 3500); // the main one
    key(Key::Ctrl('o'), 800);
    key(Key::Enter, 3500); // 004: back to birou
    typed("Salut");
    key(Key::Ctrl('t'), 6000);
    key(Key::Escape, 500);
    assert!(proc::wait(app) == 0, "test email-ciorne-cont: fereastra nu iese cu 0");
    assert!(fs::read_all("/disk/email/ciorne/trimise/ciorna-004.txt").is_ok(), "test email-ciorne-cont: trimisa");
    serial_println!("test: email-ciorne-cont: fereastra OK");

    let run = |args: &[&str]| {
        let p = proc::spawn_path("/bin/email", args).expect("test: /bin/email");
        let code = proc::wait(p);
        serial_println!("test: {} -> {}", args[1..].join(" "), code);
        assert!(code == 0, "test email-ciorne-cont: {:?}", args);
    };
    run(&["email", "salveaza", "4", "/disk/4.eml"]);
    let sent = read("/disk/4.eml");
    assert!(sent.contains("From: Birou <proba@cyber.local>") && sent.contains("dan@exemplu.ro"), "test email-ciorne-cont: expeditorul: {:?}", sent);
    put("/disk/w.txt", b"Deja semnat\r\n\r\n-- \r\nAlta semnatura\r\n");
    run(&["email", "trimite", "proba@cyber.local", "Windows", "/disk/w.txt"]);
    run(&["email", "salveaza", "5", "/disk/5.eml"]);
    let sent = read("/disk/5.eml");
    assert!(sent.contains("Alta semnatura") && sent.matches("Proba Cyber").count() == 1, "test email-ciorne-cont: semnata de doua ori: {:?}", sent); // once: the From header
    serial_println!("test: email-ciorne-cont OK");
}

/// P6-TUF-63 (coada #61), scenario `diferente` (the program; the kernel shell has its own small `compara`): two text files as a unified diff (the same text `diff -u` writes for
/// them), the same file, two binary files, two folders (only on one side, different, the same, below a subfolder), a
/// file against a folder refused; the window: the folder list, Enter on a differing file, the side-by-side view.
/// P6-TUF-64 (coada #62), scenario `planificate`: the rules of the times, the shell with "Sigur?", the runs at a fixed
/// time (a reminder for the bar, a program started), then the window: on / off, a new task, a removal given up.
#[cfg(feature = "test-planificate")]
fn test_scheduled() {
    use drivers::keyboard::{Key, push_key};
    let read = |p: &str| alloc::string::String::from_utf8_lossy(&fs::read_all(p).unwrap_or_default()).into_owned();
    let (list, state) = ("/disk/config/planificate.txt", "/disk/config/planificate.stare");
    let _ = fs::create("/disk/config", fs::Kind::Dir);
    // The rules: Saturday 2026-12-05 10:15.
    let now = shell::copii::days_from_civil(2026, 12, 5) as u64 * 86400 + 10 * 3600 + 15 * 60;
    assert!(planificate::date_text(now) == "2026-12-05 10:15", "test planificate: data {}", planificate::date_text(now));
    let fri = planificate::parse_when(&["vineri", "20:30"]).unwrap();
    assert!(planificate::date_text(planificate::last_slot(&fri, now).unwrap()) == "2026-12-04 20:30", "test planificate: vinerea trecuta");
    let daily = planificate::parse_when(&["zilnic", "08:00"]).unwrap();
    assert!(planificate::due(&daily, now - 86400, now) && !planificate::due(&daily, now - 3600, now), "test planificate: zilnic");
    assert!(planificate::date_text(planificate::next(&daily, now, now)) == "2026-12-06 08:00", "test planificate: urmatoarea");
    let every = planificate::parse_when(&["la", "4", "ore"]).unwrap();
    assert!(planificate::due(&every, now - 4 * 3600, now) && !planificate::due(&every, now - 3 * 3600, now), "test planificate: la 4 ore");
    assert!(planificate::parse_when(&["zilnic", "25:00"]).is_err() && planificate::parse_action(&["sterge", "tot"]).is_err(), "test planificate: gresite");
    serial_println!("test: planificate: reguli OK");

    let say = |args: &[&str]| {
        let r = planificate::command(args);
        serial_print!("{}", r);
        r
    };
    let _ = fs::remove(list);
    let _ = fs::remove(state);
    let r = say(&["adauga", "pastile", "zilnic", "08:00", "amintire", "ia", "pastilele"]);
    assert!(r.contains("Sigur?") && fs::kind(list).is_err(), "test planificate: a scris fara Sigur?");
    assert!(say(&["confirma"]).contains("gata"), "test planificate: confirma");
    assert!(read(list).contains("pastile | zilnic 08:00 | amintire ia pastilele | pornit"), "test planificate: lista {}", read(list));
    assert!(say(&["adauga", "x", "zilnic", "08:00", "porneste", "desktop"]).contains("tine de sistem"), "test planificate: desktop pornit din program");
    say(&["adauga", "salut", "la", "1", "ore", "porneste", "hello"]);
    say(&["confirma"]);
    say(&["opreste", "salut"]);
    assert!(say(&["renunta"]).contains("renuntat") && read(list).contains("salut | la 1 ore | porneste hello | pornit"), "test planificate: renunta");
    let l = say(&["lista"]);
    assert!(l.contains("pastile") && l.contains("salut") && l.contains("urmeaza"), "test planificate: lista: {}", l);
    serial_println!("test: planificate: din shell OK");

    // Nothing runs the moment it is added; then, as if added two days ago, both run once.
    let now = planificate::local_now();
    assert!(now > 0 && planificate::tick(now).is_empty(), "test planificate: a rulat imediat dupa adaugare");
    let old = alloc::format!("pastile {} nou\nsalut {} nou\n", now - 2 * 86400, now - 2 * 86400);
    let _ = fs::remove(state);
    fs::create(state, fs::Kind::File).expect("test: stare");
    fs::write(state, 0, old.as_bytes()).expect("test: stare");
    let ran = planificate::tick(now);
    assert!(ran.len() == 2, "test planificate: au rulat {:?}", ran);
    assert!(read("/disk/amintire.txt").starts_with("ia pastilele\n"), "test planificate: amintirea {}", read("/disk/amintire.txt"));
    assert!(planificate::tick(now + 60).is_empty(), "test planificate: a rulat de doua ori");
    assert!(read(state).contains("salut") && read(state).matches(" ok: ").count() == 2, "test planificate: starea {}", read(state));
    sched::sleep_ms(500);
    serial_println!("test: planificate: la ora fixa OK");

    let key = |k: Key, ms: u64| {
        push_key(k);
        sched::sleep_ms(ms);
    };
    let typ = |t: &str| {
        for ch in t.chars() {
            key(Key::Char(ch), 30);
        }
    };
    let app = proc::spawn_path("/bin/planificate", &["planificate"]).expect("test: /bin/planificate");
    let deadline = arch::x86_64::apic::ticks() + 10 * arch::x86_64::apic::HZ;
    while !ui::top_window().is_some_and(|(o, _)| o == app) {
        assert!(arch::x86_64::apic::ticks() < deadline, "test planificate: fereastra nu apare");
        sched::sleep_ms(50);
    }
    sched::sleep_ms(400);
    key(Key::Char(' '), 300);
    assert!(read(list).contains("pastile | zilnic 08:00 | amintire ia pastilele | pornit"), "test planificate: a oprit fara Sigur?");
    key(Key::Enter, 400);
    assert!(read(list).contains("pastile | zilnic 08:00 | amintire ia pastilele | oprit"), "test planificate: Spatiu: {}", read(list));
    key(Key::Ctrl('n'), 300);
    typ("copie-seara");
    key(Key::Tab, 50);
    for _ in 0..12 {
        key(Key::Backspace, 20);
    }
    typ("vineri 20:30");
    key(Key::Tab, 50);
    for _ in 0..9 {
        key(Key::Backspace, 20);
    }
    typ("copii");
    key(Key::Enter, 300);
    key(Key::Enter, 500);
    assert!(read(list).contains("copie-seara | vineri 20:30 | copii | pornit"), "test planificate: sarcina noua: {}", read(list));
    key(Key::Delete, 300);
    serial_println!("PLANIFICATE: captura");
    sched::sleep_ms(1500);
    key(Key::Escape, 300);
    assert!(read(list).contains("pastile |"), "test planificate: a sters dupa Esc");
    key(Key::Escape, 0);
    assert!(proc::wait(app) == 0, "test planificate: fereastra nu s-a inchis");
    // The reminder made at the fixed time is on the desktop's bar.
    let desk = proc::spawn_path("/bin/desktop", &["desktop"]).expect("test: /bin/desktop");
    sched::sleep_ms(2500);
    serial_println!("PLANIFICATE: bara");
    sched::sleep_ms(1500);
    proc::kill(desk);
    proc::wait(desk);
    serial_println!("test: planificate OK");
}

/// P6-TUF-65 (coada #63), scenario `kronos-rezumat`: Kronos summarises a text file and a PDF in the terminal (the key
/// sentences known in advance, a binary file refused), then a PDF in the window (`s` saves the summary next to it), then
/// the editor's Ctrl+R starts the window by itself.
#[cfg(feature = "test-kronos-rezumat")]
fn test_summary() {
    use drivers::keyboard::{Key, push_key};
    let model = "/disk/kronos/mic_q8_0.kgr";
    let run = |doc: &str| -> i64 {
        let pid = proc::spawn_path("/bin/kronos", &["kronos", "--model", model, "--rezuma", doc]).expect("test: /bin/kronos");
        proc::wait(pid)
    };
    assert!(run("/disk/rezumat/gradina.txt") == 0, "test rezumat: textul");
    assert!(run("/disk/rezumat/gradina.pdf") == 0, "test rezumat: PDF-ul");
    assert!(run("/disk/rezumat/date.bin") == 2, "test rezumat: fisierul binar");
    serial_println!("test: kronos rezumat: din terminal OK");

    let wait_for = |what: &str, secs: u64, ok: &dyn Fn() -> bool| {
        let deadline = arch::x86_64::apic::ticks() + secs * arch::x86_64::apic::HZ;
        while !ok() {
            assert!(arch::x86_64::apic::ticks() < deadline, "test rezumat: {}", what);
            sched::sleep_ms(50);
        }
    };
    let saved = "/disk/rezumat/gradina-rezumat.txt";
    let _ = fs::remove(saved);
    let app = proc::spawn_path("/bin/kronos", &["kronos", "--model", model, "--rezuma=/disk/rezumat/gradina.pdf"]).expect("test: /bin/kronos");
    wait_for("fereastra nu se deschide", 30, &|| ui::top_window().is_some_and(|(o, _)| o == app));
    push_key(Key::Char('s'));
    // P6-372: the file exists before its text is written (create, then write): wait for the text, not the name.
    wait_for("rezumatul nu s-a salvat", 60, &|| fs::read_all(saved).is_ok_and(|t| t.ends_with(b"\n") && t.windows(14).any(|w| w == b"In concluzie, ")));
    let text = alloc::string::String::from_utf8_lossy(&fs::read_all(saved).unwrap_or_default()).into_owned();
    assert!(text.contains("Frazele cheie") && text.contains("- In concluzie, gradina comunitatii merge bine"), "test rezumat: fisierul {:?}", text);
    sched::sleep_ms(300);
    serial_println!("KRONOS-REZUMAT: captura");
    sched::sleep_ms(1500);
    push_key(Key::Escape);
    assert!(proc::wait(app) == 0, "test rezumat: fereastra nu s-a inchis cu 0");

    // The editor: Ctrl+R on the saved file opens Kronos' window (the default model place; Esc closes it either way).
    let ed = proc::spawn_path("/bin/editor", &["editor", "/disk/rezumat/gradina.txt"]).expect("test: /bin/editor");
    wait_for("editorul nu se deschide", 20, &|| ui::top_window().is_some_and(|(o, _)| o == ed));
    sched::sleep_ms(300);
    push_key(Key::Ctrl('r'));
    wait_for("Ctrl+R nu deschide fereastra lui Kronos", 30, &|| ui::top_window().is_some_and(|(o, _)| o != ed));
    sched::sleep_ms(2000);
    push_key(Key::Escape);
    wait_for("fereastra lui Kronos nu se inchide", 30, &|| ui::top_window().is_some_and(|(o, _)| o == ed));
    push_key(Key::Ctrl('q'));
    assert!(proc::wait(ed) == 0, "test rezumat: editorul nu s-a inchis");
    serial_println!("test: kronos rezumat OK");
}

#[cfg(feature = "test-diferente")]
fn test_compare() {
    use drivers::keyboard::{Key, push_key};
    let run = |args: &[&str]| -> i64 {
        let pid = proc::spawn_path("/bin/diferente", args).expect("test: /bin/diferente");
        proc::wait(pid)
    };
    assert!(run(&["diferente", "--text", "/disk/a/schimbat.txt", "/disk/b/schimbat.txt"]) == 1, "test diferente: fisiere diferite");
    assert!(run(&["diferente", "--text", "/disk/a/la-fel.txt", "/disk/b/la-fel.txt"]) == 0, "test diferente: fisiere la fel");
    assert!(run(&["diferente", "--text", "/disk/a/poza.bin", "/disk/b/poza.bin"]) == 1, "test diferente: binare");
    assert!(run(&["diferente", "--text", "/disk/a", "/disk/b"]) == 1, "test diferente: dosare");
    assert!(run(&["diferente", "--text", "/disk/a", "/disk/a/la-fel.txt"]) == 2, "test diferente: dosar cu fisier primit");
    serial_println!("test: diferente: din terminal OK");
    let key = |k: Key, ms: u64| {
        push_key(k);
        sched::sleep_ms(ms);
    };
    let app = proc::spawn_path("/bin/diferente", &["diferente", "/disk/a", "/disk/b"]).expect("test: /bin/diferente");
    let deadline = arch::x86_64::apic::ticks() + 10 * arch::x86_64::apic::HZ;
    while !ui::top_window().is_some_and(|(o, _)| o == app) {
        assert!(arch::x86_64::apic::ticks() < deadline, "test diferente: fereastra nu apare");
        sched::sleep_ms(50);
    }
    sched::sleep_ms(400);
    key(Key::End, 150);
    key(Key::Up, 150);
    key(Key::Enter, 500);
    serial_println!("DIFERENTE: captura");
    sched::sleep_ms(800);
    key(Key::Char('n'), 300);
    key(Key::Escape, 300);
    key(Key::Escape, 0);
    assert!(proc::wait(app) == 0, "test diferente: fereastra nu s-a inchis");
    serial_println!("test: diferente OK");
}

/// P6-TUF-62 (coada #60) steps 1–3, scenario `git`: the local Git client on a repository made by the real `git` on
/// TUF (`tools/fa-git-proba.sh`: packed with deltas, one loose commit, a changed work tree). log / ramuri / show /
/// status / diff give what `git` gives; `adauga .` + `commit` write objects, index and branch that `git fsck` and
/// `git status` on TUF accept (`tools/after-git.sh`); a new repository from `init` too.
#[cfg(feature = "test-git")]
fn test_git() {
    const D: &str = "/disk/git/depozit";
    // The fixture keeps `.git` as `dotgit` (a .git folder cannot live inside our own repository).
    fs::rename("/disk/git/depozit/dotgit", "/disk/git/depozit/.git").expect("test git: dotgit -> .git");
    let run = |args: &[&str]| -> i64 {
        let pid = proc::spawn_path("/bin/git", args).expect("test: /bin/git");
        proc::wait(pid)
    };
    assert!(run(&["git", "-C", D, "log", "--scurt"]) == 0, "test git: log");
    assert!(run(&["git", "-C", D, "log", "--scurt", "os/proba"]) == 0, "test git: log os/proba");
    assert!(run(&["git", "-C", D, "ramuri"]) == 0, "test git: ramuri");
    assert!(run(&["git", "-C", D, "show", "2528407"]) == 0, "test git: show");
    assert!(run(&["git", "-C", D, "status", "--scurt"]) == 0, "test git: status");
    assert!(run(&["git", "-C", D, "diff"]) == 0, "test git: diff");
    serial_println!("test: git: citire OK");
    assert!(run(&["git", "-C", D, "adauga", "jurnal.log"]) == 2, "test git: a pus un fisier ignorat");
    assert!(run(&["git", "-C", D, "adauga", "."]) == 0, "test git: adauga");
    assert!(run(&["git", "-C", D, "commit", "-m", "Facut in OS"]) == 0, "test git: commit");
    assert!(run(&["git", "-C", D, "commit", "-m", "Iar"]) == 1, "test git: commit fara nimic nou");
    assert!(run(&["git", "-C", D, "status"]) == 0, "test git: status dupa commit");
    assert!(run(&["git", "-C", D, "log", "-n", "2"]) == 0, "test git: log dupa commit");
    assert!(run(&["git", "-C", "/disk/git/nimic", "status"]) == 2, "test git: dosar fara depozit");
    assert!(run(&["git", "init", "/disk/git/nou"]) == 0, "test git: init");
    fs::create("/disk/git/nou/salut.txt", fs::Kind::File).expect("test git: salut.txt");
    fs::write("/disk/git/nou/salut.txt", 0, b"salut din OS\n").expect("test git: salut.txt");
    assert!(run(&["git", "-C", "/disk/git/nou", "adauga", "salut.txt"]) == 0, "test git: adauga in depozitul nou");
    assert!(run(&["git", "-C", "/disk/git/nou", "commit", "-m", "Primul din OS"]) == 0, "test git: primul commit");
    assert!(run(&["git", "-C", "/disk/git/nou", "status", "--scurt"]) == 0, "test git: status depozit nou");
    serial_println!("test: git OK");
}

/// PLAN-OS 4.1 (P6-468), scenario `git-retea`: Git over our HTTPS against the real `git http-backend` behind the test
/// server (tools/git-test-server.py, 10.0.2.2:18452, the test root): without a token the clone is refused; with it the
/// repository comes whole (deltas included); the server then gets two commits from "another computer" and `pull` takes
/// them (fast-forward); a branch `os/din-os` made, committed and pushed only with `--da`; `main` and other prefixes
/// refused. `tools/after-git-retea.sh` checks both sides with the real git (fsck, clean status, the same commits).
#[cfg(feature = "test-git-retea")]
fn test_git_network() {
    assert!(net::wait_ready(5000), "test: DHCP nu a dat nicio adresa");
    add_test_root();
    let put = |path: &str, data: &[u8]| {
        let _ = fs::remove(path);
        fs::create(path, fs::Kind::File).expect("test: fisier");
        fs::write(path, 0, data).expect("test: fisier");
    };
    let run = |args: &[&str]| -> i64 {
        let pid = proc::spawn_path("/bin/git", args).expect("test: /bin/git");
        proc::wait(pid)
    };
    const URL: &str = "https://test.cyber.local:18452/Adriancu91/proba.git";
    const D: &str = "/disk/proiecte/proba";
    put("/etc/git.conf", b"ramuri = os/*\ndepozite = https://test.cyber.local:18452/Adriancu91/\ntoken = /etc/git.token\nadresa = 10.0.2.2\n");
    let _ = fs::create("/disk/proiecte", fs::Kind::Dir);
    assert!(run(&["git", "clone", URL, D]) == 2, "test git-retea: clone fara token");
    put("/etc/git.token", b"tok-git\n");
    assert!(run(&["git", "clone", URL, D]) == 0, "test git-retea: clone");
    assert!(run(&["git", "-C", D, "status", "--scurt"]) == 0, "test git-retea: status dupa clone");
    assert!(run(&["git", "-C", D, "log", "--scurt", "-n", "2"]) == 0, "test git-retea: log");
    serial_println!("test: git-retea: clone OK");
    assert!(run(&["git", "-C", D, "pull"]) == 0, "test git-retea: pull");
    assert!(run(&["git", "-C", D, "pull"]) == 0, "test git-retea: pull a doua oara");
    assert!(fs::kind("/disk/proiecte/proba/docs/adanc/a.txt").is_err(), "test git-retea: fisierul sters a ramas");
    assert!(fs::read_all("/disk/proiecte/proba/nou/n.txt").is_ok_and(|d| d.ends_with(b"a doua\n")), "test git-retea: nou/n.txt");
    serial_println!("test: git-retea: pull OK");
    assert!(run(&["git", "-C", D, "ramura-noua", "os/din-os"]) == 0, "test git-retea: ramura-noua");
    put("/disk/proiecte/proba/din-os.txt", "scris in Cyber Universe OS: ăîșț\n".as_bytes());
    assert!(run(&["git", "-C", D, "adauga", "."]) == 0, "test git-retea: adauga");
    assert!(run(&["git", "-C", D, "commit", "-m", "Din OS prin retea"]) == 0, "test git-retea: commit");
    assert!(run(&["git", "-C", D, "push"]) == 1, "test git-retea: push fara --da");
    assert!(run(&["git", "-C", D, "push", "--da"]) == 0, "test git-retea: push");
    assert!(run(&["git", "-C", D, "push", "--da"]) == 0, "test git-retea: push a doua oara");
    assert!(run(&["git", "-C", D, "push", "main", "--da"]) == 1, "test git-retea: push main");
    assert!(run(&["git", "-C", D, "push", "os/din-os", "--force"]) == 2, "test git-retea: push --force");
    assert!(fs::read_all("/disk/proiecte/proba/.git/push-jurnal.txt").is_ok_and(|d| d.windows(9).any(|w| w == b"os/din-os")), "test git-retea: jurnalul push");
    serial_println!("test: git-retea OK");
}

/// P6-TUF-61 (coada #59), scenario `inregistrare` (QEMU `hda-micro` with the `none` audio backend: the microphone gives
/// silence): the card finds its microphone path; `inregistrare 2 <file>` writes a WAV of about 2 s whose sound the card
/// really wrote (the ring starts filled with 0xA5); an existing file is refused; the window records and saves to
/// `inregistrari/`; a recording nobody reads stops by itself.
#[cfg(feature = "test-inregistrare")]
fn test_recording() {
    use drivers::keyboard::{Key, push_key};
    let run = |args: &[&str]| -> i64 {
        let pid = proc::spawn_path("/bin/inregistrare", args).expect("test: /bin/inregistrare");
        proc::wait(pid)
    };
    let input = drivers::hda::HDA.lock().as_ref().and_then(|h| h.input.clone());
    assert!(input.is_some(), "test inregistrare: placa nu are intrare");
    serial_println!("test: inregistrare: intrare {}", input.unwrap_or_default());
    assert!(run(&["inregistrare", "2", "/disk/proba.wav"]) == 0, "test inregistrare: din terminal");
    let wav = fs::read_all("/disk/proba.wav").expect("test inregistrare: proba.wav lipseste");
    let data = u32::from_le_bytes([wav[40], wav[41], wav[42], wav[43]]) as usize;
    assert!(wav.starts_with(b"RIFF") && &wav[8..16] == b"WAVEfmt " && &wav[36..40] == b"data", "test inregistrare: antet WAV gresit");
    assert!(wav.len() == 44 + data && (300_000..=384_000).contains(&data), "test inregistrare: {} octeti de sunet pentru 2 s", data);
    let marks = wav[44..].iter().filter(|&&b| b == 0xA5).count();
    assert!(marks * 100 < data, "test inregistrare: placa nu a scris sunetul ({} octeti 0xA5)", marks);
    serial_println!("test: inregistrare: {} octeti de sunet scrisi de placa", data);
    assert!(fs::kind("/disk/.proba.wav.tmp").is_err(), "test inregistrare: fisierul temporar a ramas");
    assert!(run(&["inregistrare", "1", "/disk/proba.wav"]) == 1, "test inregistrare: a scris peste un fisier");
    assert!(run(&["inregistrare", "0"]) == 1, "test inregistrare: 0 secunde primite");

    let app = proc::spawn_path("/bin/inregistrare", &["inregistrare"]).expect("test: /bin/inregistrare");
    let deadline = arch::x86_64::apic::ticks() + 10 * arch::x86_64::apic::HZ;
    while !ui::top_window().is_some_and(|(o, _)| o == app) {
        assert!(arch::x86_64::apic::ticks() < deadline, "test inregistrare: fereastra nu apare");
        sched::sleep_ms(50);
    }
    sched::sleep_ms(300);
    push_key(Key::Char(' '));
    sched::sleep_ms(1500);
    serial_println!("INREGISTRARE: captura");
    sched::sleep_ms(700);
    push_key(Key::Char(' '));
    sched::sleep_ms(800);
    push_key(Key::Escape);
    assert!(proc::wait(app) == 0, "test inregistrare: fereastra nu s-a inchis");
    let saved = fs::read_all("/disk/inregistrari/inregistrare-001.wav").expect("test inregistrare: inregistrare-001.wav lipseste");
    assert!(saved.len() > 44 + 192_000, "test inregistrare: fereastra a salvat doar {} octeti", saved.len());

    assert!(drivers::hda::HDA.lock().as_mut().is_some_and(|h| h.record_start().is_ok()), "test inregistrare: pornirea din nucleu");
    sched::sleep_ms(2600);
    assert!(drivers::hda::HDA.lock().as_ref().is_some_and(|h| !h.recording), "test inregistrare: nu s-a oprit singura");
    serial_println!("test: inregistrare OK");
}

/// P6-TUF-60 (coada #58), scenario `agenda`: the agenda and contacts, encrypted with a key that lives only in the vault.
/// Without a vault it stays locked; with a TEST vault (small Argon2, a test password) the key is made in the vault,
/// never as a file, and the file on the disk holds no plain text; the window adds an event for today and deletes a
/// contact (Delete twice); a closed vault locks it again, an opened one shows everything; one changed byte is refused.
#[cfg(feature = "test-agenda")]
fn test_agenda() {
    use drivers::keyboard::{Key, push_key};
    let run = |prog: &str, args: &[&str]| -> i64 {
        let pid = proc::spawn_path(prog, args).expect("test: program");
        proc::wait(pid)
    };
    let put = |p: &str, data: &[u8]| {
        let _ = fs::remove(p);
        fs::create(p, fs::Kind::File).expect("test: fisier nou");
        fs::write(p, 0, data).expect("test: scriere");
    };
    assert!(run("/bin/agenda", &["agenda", "lista"]) == 1, "test agenda: s-a deschis fara seif");
    serial_println!("test: agenda: fara seif ramane blocata");
    put("/disk/parola-agenda.txt", b"parola-de-test-agenda\n");
    assert!(run("/bin/seif", &["seif", "creeaza", "--test", "--parola-din", "/disk/parola-agenda.txt"]) == 0, "test agenda: seiful de test");
    assert!(run("/bin/agenda", &["agenda", "adauga", "2026-12-24", "18:00", "Cina", "de", "Craciun"]) == 0, "test agenda: adauga");
    assert!(seif::get("/disk/agenda.cheie").is_some_and(|k| k.len() == 32), "test agenda: cheia nu e in seif");
    assert!(fs::kind("/disk/agenda.cheie").is_err(), "test agenda: cheia e scrisa ca fisier");
    let file = fs::read_all("/disk/agenda/agenda.cus").expect("test agenda: agenda.cus lipseste");
    assert!(file.starts_with(b"CYBAGND1") && !file.windows(7).any(|w| w == b"Craciun"), "test agenda: fisierul nu e criptat");
    serial_println!("test: agenda: cheia doar in seif, fisierul criptat ({} octeti)", file.len());
    assert!(run("/bin/agenda", &["agenda", "contact-nou", "Ion", "Popescu,", "0722", "000", "111,", "ion@exemplu.ro"]) == 0, "test agenda: contact");
    assert!(run("/bin/agenda", &["agenda", "adauga", "2026-02-30", "zi", "gresita"]) == 1, "test agenda: data gresita primita");
    assert!(run("/bin/agenda", &["agenda", "contacte", "popescu"]) == 0, "test agenda: contacte");

    let key = |k: Key, ms: u64| {
        push_key(k);
        sched::sleep_ms(ms);
    };
    let typing = |s: &str| {
        for c in s.chars() {
            push_key(Key::Char(c));
            sched::sleep_ms(40);
        }
    };
    let app = proc::spawn_path("/bin/agenda", &["agenda"]).expect("test: /bin/agenda");
    let deadline = arch::x86_64::apic::ticks() + 10 * arch::x86_64::apic::HZ;
    while !ui::top_window().is_some_and(|(o, _)| o == app) {
        assert!(arch::x86_64::apic::ticks() < deadline, "test agenda: fereastra nu apare");
        sched::sleep_ms(50);
    }
    sched::sleep_ms(500);
    key(Key::Ctrl('n'), 300); // the date is today already; the hour field is the one in use
    typing("09:30");
    key(Key::Tab, 100);
    typing("Sedinta de proba");
    key(Key::Enter, 600);
    serial_println!("AGENDA: captura");
    sched::sleep_ms(800);
    key(Key::Tab, 300);
    key(Key::Delete, 300);
    key(Key::Delete, 600);
    key(Key::Escape, 0);
    assert!(proc::wait(app) == 0, "test agenda: fereastra nu s-a inchis");
    assert!(run("/bin/agenda", &["agenda", "azi"]) == 0, "test agenda: azi");
    assert!(run("/bin/agenda", &["agenda", "contacte"]) == 0, "test agenda: contacte dupa stergere");

    seif::close();
    assert!(run("/bin/agenda", &["agenda", "lista"]) == 1, "test agenda: s-a deschis cu seiful inchis");
    assert!(run("/bin/seif", &["seif", "deschide", "--parola-din", "/disk/parola-agenda.txt"]) == 0, "test agenda: seiful nu se deschide");
    assert!(run("/bin/agenda", &["agenda", "lista"]) == 0, "test agenda: lista dupa redeschidere");
    let mut bad = fs::read_all("/disk/agenda/agenda.cus").expect("test agenda: agenda.cus");
    let at = bad.len() / 2;
    bad[at] ^= 1;
    put("/disk/agenda/agenda.cus", &bad);
    assert!(run("/bin/agenda", &["agenda", "lista"]) == 1, "test agenda: un octet schimbat a trecut");
    serial_println!("test: agenda OK");
}

/// P6-TUF-59 (coada #57), scenario `foto`: the image editor without a window (steps, a PNG that opens again, refusals)
/// and in its window (turn, crop frame, resize, undo, gray, Ctrl+S to a new file, Esc twice when not saved).
#[cfg(feature = "test-foto")]
fn test_photo_editor() {
    use drivers::keyboard::{Key, push_key};
    let run = |args: &[&str]| -> i64 {
        let pid = proc::spawn_path("/bin/foto", args).expect("test: /bin/foto");
        proc::wait(pid)
    };
    let steps = ["foto", "/disk/poze/a-peisaj.png", "-o", "/disk/poze/iesire.png", "marime", "50%", "dreapta", "lumina", "20",
        "decupeaza", "5", "5", "30", "40", "gri"];
    assert!(run(&steps) == 0, "test foto: pasii fara fereastra");
    let out = fs::read_all("/disk/poze/iesire.png").expect("test foto: iesire.png lipseste");
    assert!(out.starts_with(b"\x89PNG\r\n\x1a\n"), "test foto: iesire.png nu e PNG");
    serial_println!("test: foto: iesire.png are {} octeti", out.len());
    assert!(run(&["foto", "/disk/poze/iesire.png", "-o", "/disk/poze/iesire-2.png", "stanga"]) == 0, "test foto: PNG-ul nou nu se deschide");
    assert!(run(&steps) == 1, "test foto: a scris peste un fisier");
    assert!(run(&["foto", "/disk/poze/a-peisaj.png", "-o", "/disk/poze/x.png", "decupeaza", "100", "80", "50", "50"]) == 1,
        "test foto: decupare in afara pozei primita");
    assert!(run(&["foto", "/disk/poze/a-peisaj.png", "-o", "/disk/poze/x.png", "zboara"]) == 1, "test foto: pas necunoscut primit");
    serial_println!("test: foto: refuzurile merg");

    let key = |k: Key, ms: u64| {
        push_key(k);
        sched::sleep_ms(ms);
    };
    let app = proc::spawn_path("/bin/foto", &["foto", "/disk/poze/b-color.jpg"]).expect("test: /bin/foto");
    let deadline = arch::x86_64::apic::ticks() + 10 * arch::x86_64::apic::HZ;
    while !ui::top_window().is_some_and(|(o, _)| o == app) {
        assert!(arch::x86_64::apic::ticks() < deadline, "test foto: fereastra nu apare");
        sched::sleep_ms(50);
    }
    sched::sleep_ms(500);
    key(Key::Char('r'), 400);
    key(Key::Char('c'), 300);
    key(Key::Right, 150);
    key(Key::Tab, 150);
    key(Key::Left, 150);
    key(Key::Up, 400);
    serial_println!("FOTO: captura");
    sched::sleep_ms(800);
    key(Key::Enter, 400);
    key(Key::Char('z'), 300);
    key(Key::Down, 150);
    key(Key::Down, 150);
    key(Key::Enter, 400);
    key(Key::Char('u'), 300);
    key(Key::Char('g'), 300);
    key(Key::Ctrl('s'), 800);
    let saved = fs::read_all("/disk/poze/b-color-editat.png").expect("test foto: b-color-editat.png lipseste");
    assert!(saved.starts_with(b"\x89PNG"), "test foto: salvarea nu e PNG");
    key(Key::Char('+'), 300);
    key(Key::Escape, 500);
    assert!(ui::window_of(app).is_some(), "test foto: s-a inchis cu modificari nesalvate");
    key(Key::Escape, 0);
    assert!(proc::wait(app) == 0, "test foto: nu s-a inchis cu Esc a doua oara");
    serial_println!("test: foto OK");
}

/// P6-TUF-56 (coada #54), scenario `blocare`: without a vault the screen does not lock; with one, `blocare` locks it
/// and closes the vault; the lock screen hides every window (also from screenshots) and takes every key; a wrong
/// password leaves it locked, the right one unlocks it and opens the vault; idle time locks it by itself; after three
/// wrong passwords typing waits 30 s.
#[cfg(feature = "test-blocare")]
fn test_lock_screen() {
    use drivers::keyboard::{Key, push_key};
    let wait_for = |what: &str, secs: u64, ok: &dyn Fn() -> bool| {
        let deadline = arch::x86_64::apic::ticks() + secs * arch::x86_64::apic::HZ;
        while !ok() {
            assert!(arch::x86_64::apic::ticks() < deadline, "test blocare: {}", what);
            sched::sleep_ms(50);
        }
    };
    let typed = |s: &str| {
        for c in s.chars() {
            push_key(Key::Char(c));
            sched::sleep_ms(40);
        }
        push_key(Key::Enter);
    };
    // A window, so the window server runs.
    let app = proc::spawn_path("/bin/despre", &["despre"]).expect("test: /bin/despre");
    wait_for("fereastra nu apare", 10, &|| ui::top_window().is_some_and(|(o, _)| o == app));
    // No vault yet: nothing could unlock the screen, so it is not locked.
    let b = proc::spawn_path("/bin/blocare", &["blocare"]).expect("test: /bin/blocare");
    sched::sleep_ms(1500);
    assert!(!ui::locked(), "test blocare: blocat fara seif");
    proc::kill(b);
    proc::wait(b);
    serial_println!("test: blocare: fara seif nu se blocheaza");
    seif::create("/disk/seif.cus", b"parola-ecran", cyber_crypto::argon2::Params { m: 1024, t: 1, p: 1 }).expect("test blocare: seif");
    let b = proc::spawn_path("/bin/blocare", &["blocare"]).expect("test: /bin/blocare");
    assert!(proc::wait(b) == 0, "test blocare: blocare a esuat");
    assert!(ui::locked() && seif::is_closed(), "test blocare: ecranul nu e blocat sau seiful e deschis");
    assert!(ui::capture(0, true).is_err(), "test blocare: o captura a unei ferestre in timp ce e blocat");
    serial_println!("test: blocare: blocat, seiful inchis, capturile nu vad ferestrele");
    sched::sleep_ms(500);
    serial_println!("BLOCARE: captura");
    sched::sleep_ms(1500);
    typed("gresita");
    sched::sleep_ms(3000);
    assert!(ui::locked() && seif::is_closed(), "test blocare: parola gresita a deblocat");
    typed("parola-ecran");
    wait_for("parola buna nu deblocheaza", 10, &|| !ui::locked());
    assert!(seif::status() == 2, "test blocare: seiful nu s-a deschis cu parola buna");
    serial_println!("test: blocare: parola gresita refuzata, parola buna deblocheaza si deschide seiful");
    // Idle: no key and no mouse for 2 s.
    ui::set_idle_lock_ms(2000);
    wait_for("nu se blocheaza singur", 10, &|| ui::locked());
    ui::set_idle_lock_ms(0);
    serial_println!("test: blocare: blocat singur dupa 2 s fara folosire");
    for _ in 0..3 {
        typed("nu");
        sched::sleep_ms(1500);
    }
    typed("parola-ecran");
    sched::sleep_ms(2000);
    assert!(ui::locked(), "test blocare: a mers dupa 3 parole gresite fara asteptare");
    serial_println!("test: blocare: dupa 3 parole gresite se asteapta");
    sched::sleep_ms(29_000);
    push_key(Key::Escape);
    typed("parola-ecran");
    wait_for("nu se deblocheaza dupa asteptare", 10, &|| !ui::locked());
    proc::kill(app);
    proc::wait(app);
    serial_println!("test: blocare OK");
}

/// P6-TUF-55 (coada #53), scenario `retea-setari`: the Network window sets a fixed address (asks "Sigur?" first),
/// the kernel uses it at once and the settings file keeps it; the connection test checks the gateway and the name
/// server (a wrong one fails); back to DHCP from the window; the boot-time reading of the `retea*` keys.
#[cfg(feature = "test-retea-setari")]
fn test_network_settings() {
    use alloc::string::String;
    use drivers::keyboard::{Key, push_key};
    let wait_for = |what: &str, secs: u64, ok: &dyn Fn() -> bool| {
        let deadline = arch::x86_64::apic::ticks() + secs * arch::x86_64::apic::HZ;
        while !ok() {
            assert!(arch::x86_64::apic::ticks() < deadline, "test retea-setari: {}", what);
            sched::sleep_ms(50);
        }
    };
    let keys = |ks: &[Key]| {
        for k in ks {
            push_key(*k);
            sched::sleep_ms(120);
        }
        sched::sleep_ms(300);
    };
    let typed = |s: &str| {
        for c in s.chars() {
            push_key(Key::Char(c));
            sched::sleep_ms(60);
        }
    };
    let cfg = || net::config().expect("test retea-setari: fara placa");
    let settings = || String::from_utf8(fs::read_all("/disk/config/settings.toml").unwrap_or_default()).unwrap_or_default();
    assert!(net::wait_ready(5000), "test: DHCP nu a dat nicio adresa");
    assert!(cfg().ip == [10, 0, 2, 15] && net::mode() == net::Mode::Dhcp { dns: None }, "test retea-setari: DHCP la inceput");
    let app = proc::spawn_path("/bin/network", &["network"]).expect("test: /bin/network");
    wait_for("fereastra nu apare", 10, &|| ui::top_window().is_some_and(|(o, _)| o == app));
    sched::sleep_ms(500);
    // Mode: fixed; the fields start from DHCP's values. A new address and a name server, then Aplica twice.
    keys(&[Key::Tab, Key::Enter, Key::Tab]);
    keys(&[Key::Backspace; 12]);
    typed("10.0.2.50");
    keys(&[Key::Tab, Key::Tab, Key::Tab]);
    typed("10.0.2.3");
    keys(&[Key::Tab, Key::Enter]);
    assert!(cfg().ip == [10, 0, 2, 15], "test retea-setari: s-a aplicat fara \"Sigur?\"");
    keys(&[Key::Enter]);
    wait_for("adresa fixa nu s-a aplicat", 5, &|| cfg().ip == [10, 0, 2, 50]);
    let c = cfg();
    assert!(c.mask == [255, 255, 255, 0] && c.gateway == [10, 0, 2, 2] && c.dns == [10, 0, 2, 3], "test retea-setari: {:?}", c);
    let s = settings();
    for want in ["retea = \"fix\"", "retea_ip = \"10.0.2.50\"", "retea_masca = \"255.255.255.0\"", "retea_ruta = \"10.0.2.2\"", "retea_dns = \"10.0.2.3\""] {
        assert!(s.contains(want), "test retea-setari: setarile nu au {}:\n{}", want, s);
    }
    serial_println!("test: retea-setari: adresa fixa 10.0.2.50 aplicata si salvata");
    // The connection test with the fixed address: card, gateway, DNS (answers or not, depending on the host).
    keys(&[Key::Tab, Key::Enter]);
    sched::sleep_ms(9000);
    serial_println!("RETEA: captura");
    sched::sleep_ms(1500);
    // A name server that does not exist: DHCP again, with it chosen by hand; the test says DNS does not answer.
    net::set_mode(net::Mode::Dhcp { dns: Some([10, 0, 2, 99]) });
    wait_for("DHCP nu revine", 10, &|| cfg().ip == [10, 0, 2, 15]);
    assert!(cfg().dns == [10, 0, 2, 99], "test retea-setari: DNS ales de mana: {:?}", cfg());
    serial_println!("test: retea-setari: DHCP din nou, cu DNS ales de mana");
    keys(&[Key::Enter]);
    sched::sleep_ms(12000);
    // Back to DHCP from the window, the name server field emptied: DHCP's own server again, the address kept.
    keys(&[Key::Tab, Key::Tab, Key::Enter, Key::Tab]);
    keys(&[Key::Backspace; 12]);
    keys(&[Key::Tab, Key::Enter, Key::Enter]);
    wait_for("DNS-ul DHCP nu revine", 5, &|| cfg().dns == [10, 0, 2, 3]);
    assert!(cfg().ip == [10, 0, 2, 15] && net::mode() == net::Mode::Dhcp { dns: None }, "test retea-setari: inapoi la DHCP");
    let s = settings();
    assert!(s.contains("retea = \"dhcp\"") && s.contains("retea_dns = \"\""), "test retea-setari: setarile DHCP:\n{}", s);
    serial_println!("test: retea-setari: inapoi la DHCP din fereastra, salvat");
    push_key(Key::Escape);
    proc::wait(app);
    // At start-up: the keys are read (a fixed address), a broken one is ignored.
    fs::write("/disk/config/settings.toml", 0, b"retea = \"fix\"\nretea_ip = \"10.0.2.60\"\nretea_masca = \"255.255.255.0\"\nretea_ruta = \"10.0.2.2\"\nretea_dns = \"10.0.2.3\"\n").expect("test: setari");
    apply_settings();
    assert!(cfg().ip == [10, 0, 2, 60], "test retea-setari: setarile de la pornire: {:?}", cfg());
    net::set_mode(net::Mode::Dhcp { dns: None });
    wait_for("DHCP nu revine dupa pornire", 10, &|| cfg().ip == [10, 0, 2, 15]);
    serial_println!("test: retea-setari: adresa fixa citita la pornire, apoi DHCP din nou");
    serial_println!("test: retea-setari OK");
}

/// P6-TUF-54 (coada #52), scenario `dispozitive`: the device manager on QEMU with a USB keyboard and mouse and an
/// HD Audio card. The kernel's lines name the driver that started each device; the window opens on PCI (screenshot),
/// Tab goes to USB and Drivere, `s` saves the report, which has the same rows.
#[cfg(feature = "test-dispozitive")]
fn test_devices() {
    use alloc::string::String;
    use drivers::keyboard::{Key, push_key};
    let wait_for = |what: &str, ok: &dyn Fn() -> bool| {
        let deadline = arch::x86_64::apic::ticks() + 10 * arch::x86_64::apic::HZ;
        while !ok() {
            assert!(arch::x86_64::apic::ticks() < deadline, "test dispozitive: {}", what);
            sched::sleep_ms(50);
        }
    };
    let top_named = |name: &str| -> Option<u64> {
        let (owner, _) = ui::top_window()?;
        proc::list().into_iter().find(|(id, n)| *id == owner && n == name).map(|(id, _)| id)
    };
    // The kernel side: what started and what did not.
    let lines = hw::dispozitive::lines();
    let has = |start: &str, end: &str| lines.iter().any(|l| l.starts_with(start) && l.ends_with(end));
    assert!(has("pci\t00:1f.2\t8086:2922", "\tahci\tpornit"), "test dispozitive: AHCI fara driver pornit: {:?}", lines);
    assert!(lines.iter().any(|l| l.starts_with("pci\t") && l.contains("\t8086:10d3\t") && l.ends_with("\te1000\tpornit")), "test dispozitive: placa de retea");
    assert!(lines.iter().any(|l| l.starts_with("pci\t") && l.ends_with("\txhci\tpornit")), "test dispozitive: controlerul USB");
    assert!(lines.iter().any(|l| l.starts_with("pci\t") && l.contains("\t8086:2668\t") && l.ends_with("\thda\tpornit")), "test dispozitive: placa de sunet");
    assert!(has("pci\t00:00.0\t8086:29c0", "nu are nevoie de driver"), "test dispozitive: puntea gazda");
    assert!(lines.iter().any(|l| l.starts_with("pci\t") && l.contains("\t1234:1111\t") && l.ends_with("fara driver propriu")), "test dispozitive: placa video");
    assert!(lines.iter().any(|l| l.starts_with("usb\t") && l.contains("\t0627:0001\t") && l.ends_with("\tusb-hid\tpornit")), "test dispozitive: tastatura USB");
    assert!(lines.iter().filter(|l| l.starts_with("usb\t") && l.ends_with("\tusb-hid\tpornit")).count() == 2, "test dispozitive: tastatura si mouse-ul USB");
    serial_println!("test: dispozitive: {} randuri de la nucleu, driverele pornite sunt cele asteptate", lines.len());
    let app = proc::spawn_path("/bin/dispozitive", &["dispozitive"]).expect("test: /bin/dispozitive");
    wait_for("fereastra nu apare", &|| top_named("dispozitive").is_some());
    sched::sleep_ms(1500);
    serial_println!("DISPOZITIVE: captura");
    sched::sleep_ms(1500); // the harness saves the screen now
    for k in [Key::Tab, Key::Down, Key::Tab, Key::Char('s')] {
        push_key(k);
        sched::sleep_ms(400);
    }
    sched::sleep_ms(800);
    let report = String::from_utf8(fs::read_all("/disk/raport/dispozitive.txt").expect("test dispozitive: raportul lipseste")).unwrap_or_default();
    for want in ["== PCI (", "00:1f.2 | 8086:2922 |", "| ahci | pornit", "== USB (", "| usb-hid | pornit", "== Drivere (", "xhci | controlerul USB |", "ps2 | tastatura si mouse-ul PS/2"] {
        assert!(report.contains(want), "test dispozitive: raportul nu are {:?}:\n{}", want, report);
    }
    serial_println!("test: dispozitive: raportul salvat are filele PCI, USB si Drivere");
    push_key(Key::Char('q'));
    proc::wait(app);
    serial_println!("test: dispozitive OK");
}

/// P6-TUF-46 (coada #44), scenario `istoric`: the 24 h history. The text format both ways; the saved file's samples older
/// than 24 h (and from the future) are dropped at start; the recorder writes `/etc/istoric-sistem.txt` and, every 10
/// samples, the disk's copy; the monitor's "Ultimele 24 h" view draws it (screenshot), `i` goes back to 60 s.
#[cfg(feature = "test-istoric")]
fn test_history() {
    use alloc::{string::String, vec::Vec};
    use hw::istoric::{self, Sample};
    let s = |minute: u64, temp: Option<u32>, mem: u32, cpu: u8| Sample { minute, boot: false, temp, mem_mib: mem, total_mib: 1024, cpu };
    let a = [s(100, Some(55), 300, 12), s(101, None, 310, 0), Sample { minute: 7, boot: true, temp: Some(40), mem_mib: 1, total_mib: 2, cpu: 100 }];
    let t = istoric::text(&a);
    assert!(istoric::parse(&t) == a, "test istoric: textul dus-intors: {:?}", t);
    assert!(istoric::parse("# x\n1 2 3\nzz - 1 2 3\n5 - 1 2 300\n5 x 1 2 3\n").len() == 1, "test istoric: randuri stricate");
    let now = 30_000_000u64;
    let kept = istoric::recent(Vec::from([s(now - 1440, None, 1, 1), s(now - 1439, None, 2, 2), s(now + 60, None, 3, 3), s(now - 5, None, 4, 4), s(now - 5, None, 5, 5)]), now);
    assert!(kept.iter().map(|x| x.mem_mib).collect::<Vec<_>>() == [2, 4], "test istoric: ultimele 24 h: {:?}", kept);
    serial_println!("test: istoric: formatul si pastrarea ultimelor 24 h OK");
    // A saved day: 25 h ago (dropped) and the last 3 hours, one sample every 2 minutes, with temperatures.
    let t = drivers::rtc::now().expect("test istoric: fara ceas");
    let now = shell::copii::days_from_civil(t.year as i64, t.month as i64, t.day as i64) as u64 * 1440 + t.hour as u64 * 60 + t.minute as u64;
    let mut saved: Vec<Sample> = Vec::from([s(now - 25 * 60, Some(99), 999, 99)]);
    for i in 0..90u64 {
        let m = now - 180 + i * 2;
        let wave = (i % 30) as u32;
        saved.push(s(m, Some(45 + if wave < 15 { wave * 2 } else { (30 - wave) * 2 }), 280 + (i as u32 * 3) % 200, (i * 7 % 100) as u8));
    }
    let _ = fs::create("/disk/config", fs::Kind::Dir);
    let body = istoric::text(&saved);
    let _ = fs::remove(istoric::SAVED);
    fs::create(istoric::SAVED, fs::Kind::File).expect("test istoric: fisierul salvat");
    assert!(fs::write(istoric::SAVED, 0, body.as_bytes()) == Ok(body.len()));
    istoric::start(150);
    let deadline = arch::x86_64::apic::ticks() + 10 * arch::x86_64::apic::HZ;
    let live = || String::from_utf8(fs::read_all(istoric::LIVE).unwrap_or_default()).unwrap_or_default();
    while istoric::parse(&live()).len() < 91 {
        assert!(arch::x86_64::apic::ticks() < deadline, "test istoric: {} nu se scrie: {:?}", istoric::LIVE, live().len());
        sched::sleep_ms(50);
    }
    let got = istoric::parse(&live());
    assert!((91..=92).contains(&got.len()) && got.iter().all(|x| x.mem_mib != 999), "test istoric: {} masuratori", got.len());
    let last = got.last().unwrap();
    assert!(last.minute >= now && last.temp.is_none() && last.mem_mib > 0 && last.total_mib >= last.mem_mib, "test istoric: masuratoarea noua {:?}", last);
    serial_println!("test: istoric: 90 masuratori salvate luate inapoi, cea de 25 h aruncata, cea noua ({} MiB) adaugata OK", last.mem_mib);
    sched::sleep_ms(2500); // 10+ samples: the disk's copy is written again
    let disk = istoric::parse(&String::from_utf8(fs::read_all(istoric::SAVED).unwrap_or_default()).unwrap_or_default());
    assert!((91..=92).contains(&disk.len()) && disk.iter().all(|x| x.mem_mib != 999), "test istoric: copia de pe disc: {}", disk.len());
    serial_println!("test: istoric: copia de pe disc rescrisa OK");
    // The monitor: `i` = the 24 h view.
    let monitor = proc::spawn_path("/bin/monitor", &["monitor"]).expect("test: monitor");
    let deadline = arch::x86_64::apic::ticks() + 10 * arch::x86_64::apic::HZ;
    while !ui::top_window().is_some_and(|(o, _)| o == monitor) {
        assert!(arch::x86_64::apic::ticks() < deadline, "test istoric: monitorul nu porneste");
        sched::sleep_ms(50);
    }
    sched::sleep_ms(500);
    drivers::keyboard::push_key(drivers::keyboard::Key::Char('i'));
    sched::sleep_ms(800);
    serial_println!("ISTORIC: captura");
    sched::sleep_ms(1500); // the harness saves the screen now
    drivers::keyboard::push_key(drivers::keyboard::Key::Char('i'));
    sched::sleep_ms(300);
    drivers::keyboard::push_key(drivers::keyboard::Key::Char('q'));
    assert!(proc::wait(monitor) == 0, "test istoric: monitorul nu iese cu 0");
    serial_println!("test: istoric OK");
}

#[cfg(feature = "test-editor-fisiere")]
fn test_editor_files() {
    use alloc::{string::String, vec::Vec};
    use drivers::keyboard::{Key, push_key};
    let text = |p: &str| String::from_utf8(fs::read_all(p).unwrap_or_default()).unwrap_or_default();
    let put = |p: &str, d: &str| {
        let _ = fs::remove(p);
        fs::create(p, fs::Kind::File).expect("test editor-fisiere: fisier");
        assert!(fs::write(p, 0, d.as_bytes()) == Ok(d.len()));
    };
    let _ = fs::create("/disk/documente", fs::Kind::Dir);
    let _ = fs::create("/disk/documente/scrisori", fs::Kind::Dir);
    put("/disk/documente/a.txt", "prima varianta\n");
    put("/disk/documente/b.txt", "b vechi\n");
    put("/disk/documente/scrisori/c.txt", "scrisoare\n");
    // Every file in the editor's trash (any time stamp): path inside the stamp -> text.
    let trash = || -> Vec<(String, String)> {
        let mut v = Vec::new();
        for (stamp, _) in fs::list("/disk/.cos/editor").unwrap_or_default() {
            for (name, _) in fs::list(&alloc::format!("/disk/.cos/editor/{}/documente", stamp)).unwrap_or_default() {
                let p = alloc::format!("/disk/.cos/editor/{}/documente/{}", stamp, name);
                v.push((alloc::format!("documente/{}", name), text(&p)));
            }
        }
        v.sort();
        v
    };
    let ed = proc::spawn_path("/bin/editor", &["editor", "/disk/documente/a.txt"]).expect("test: /bin/editor");
    let deadline = arch::x86_64::apic::ticks() + 10 * arch::x86_64::apic::HZ;
    while !ui::top_window().is_some_and(|(o, _)| o == ed) {
        assert!(arch::x86_64::apic::ticks() < deadline, "test editor-fisiere: fereastra nu porneste");
        sched::sleep_ms(50);
    }
    sched::sleep_ms(500);
    let keys = |s: &str| {
        for c in s.chars() {
            push_key(match c {
                '\n' => Key::Enter,
                '\t' => Key::Tab,
                '\u{2193}' => Key::Down,
                c => Key::Char(c),
            });
            sched::sleep_ms(30);
        }
        sched::sleep_ms(300);
    };
    let ctrl = |c: char| {
        push_key(Key::Ctrl(c));
        sched::sleep_ms(400);
    };
    // 1. Saving over a.txt: the old one in the trash; a second save does not add another.
    keys("X");
    ctrl('s');
    assert!(text("/disk/documente/a.txt") == "Xprima varianta\n", "test editor-fisiere: a.txt = {:?}", text("/disk/documente/a.txt"));
    keys("Y");
    ctrl('s');
    assert!(text("/disk/documente/a.txt") == "XYprima varianta\n");
    let t = trash();
    assert!(t == [(String::from("documente/a.txt"), String::from("prima varianta\n"))], "test editor-fisiere: cosul: {:?}", t);
    serial_println!("test: editor-fisiere: salvarea peste a.txt pune varianta veche in cos (o data) OK");
    // 2. Ctrl+O: Tab to the stick (none here) and back, `scr` + Enter goes into scrisori/, `c` + Enter opens c.txt.
    ctrl('o');
    keys("\t");
    keys("\t");
    keys("documente/scr\n");
    keys("c\n");
    sched::sleep_ms(300);
    // 3. A new tab, Save as: the list of /disk/documente/scrisori/ (screenshot), `..` with Down + Enter goes up,
    // `b.txt` exists -> asks; the second Enter saves and b's old version goes to the trash.
    ctrl('n');
    keys("text nou");
    ctrl('s');
    sched::sleep_ms(500);
    serial_println!("EDITOR-FISIERE: captura");
    sched::sleep_ms(1500); // the harness saves the screen now
    keys("\u{2193}\n");
    keys("b.txt\n");
    assert!(text("/disk/documente/b.txt") == "b vechi\n", "test editor-fisiere: b.txt inlocuit fara a doua confirmare");
    keys("\n");
    assert!(text("/disk/documente/b.txt") == "text nou", "test editor-fisiere: b.txt = {:?}", text("/disk/documente/b.txt"));
    let t = trash();
    assert!(t.len() == 2 && t[1] == (String::from("documente/b.txt"), String::from("b vechi\n")), "test editor-fisiere: cosul: {:?}", t);
    serial_println!("test: editor-fisiere: Salveaza ca peste b.txt cere Enter din nou, cel vechi in cos OK");
    ctrl('q');
    assert!(proc::wait(ed) == 0, "test editor-fisiere: editorul nu iese cu 0");
    fs::flush("/disk").expect("test: golirea discului");
    serial_println!("test: editor-fisiere OK");
}

#[cfg(feature = "test-kronos-fereastra")]
fn test_kronos_window() {
    use drivers::keyboard::{Key, push_key};
    use input::{MouseEvent, push_mouse};
    let wait_for = |what: &str, secs: u64, ok: &dyn Fn() -> bool| {
        let deadline = arch::x86_64::apic::ticks() + secs * arch::x86_64::apic::HZ;
        while !ok() {
            assert!(arch::x86_64::apic::ticks() < deadline, "test kronos fereastra: {}", what);
            sched::sleep_ms(50);
        }
    };
    let typed = |s: &str| {
        for c in s.chars() {
            push_key(if c == '\n' { Key::Enter } else { Key::Char(c) });
            sched::sleep_ms(60);
        }
    };
    let hist = "/disk/kronos-fereastra.txt";
    let text = || alloc::string::String::from_utf8(fs::read_all(hist).unwrap_or_default()).unwrap_or_default();
    let _ = fs::remove(hist);
    // RO81-1 (hub e25-revizie-os T81): the window's gold marks and text colour are the theme's in force (`tema::DARK` /
    // `tema::LIGHT` in user/src/tema.rs: highlight, text), not always the dark theme's; the kernel keeps the same choice.
    let (gold, ink): (u32, u32) = if ui::server::light() { (0x10_60_A0, 0x20_30_40) } else { (0xF5_B9_42, 0xE6_F1_FF) };
    let _ = fs::remove("/disk/kronos-fereastra-vechi-1.txt");
    // P6-685 (C-215 (A) item 2): an answer cut at the budget ends at its last whole sentence; the cut on fixed texts.
    let cut = proc::spawn_path("/bin/kronos", &["kronos", "--test-taiere"]).expect("test kronos fereastra: /bin/kronos");
    assert!(proc::wait(cut) == 0, "test kronos fereastra: taierea la ultima propozitie intreaga");
    serial_println!("test: kronos fereastra: raspunsul taiat la buget se opreste la ultima propozitie intreaga OK");
    // Mărunt B (hub e25-revizie-os trecerea 86): decisions on yesterday's and today's answers in turn, in one discussion.
    let days = proc::spawn_path("/bin/kronos", &["kronos", "--test-zile", "/disk/proba-zile"]).expect("test kronos fereastra: /bin/kronos");
    assert!(proc::wait(days) == 0, "test kronos fereastra: fisierele zilelor (marunt B)");
    serial_println!("test: kronos fereastra: hotarari pe ieri si pe azi in aceeasi discutie: fara rand gol in plus (marunt B) OK");
    // P6-712: with KVM (the TUF bench) a 12-symbol answer of the tiny model ended between two looks of the test
    // ("n-am prins fereastra cat Kronos scrie", 6 runs in a row); 150 ms after each symbol keeps it on screen >= 1.8 s.
    let args = ["kronos", "--model", "/disk/kronos/mic_q8_0.kgr", "--n", "12", "--istoric", hist, "--test-pauza-simbol", "150", "--fereastra"];
    let app = proc::spawn_path("/bin/kronos", &args).expect("test kronos fereastra: /bin/kronos");
    wait_for("fereastra nu se deschide", 30, &|| ui::top_window().is_some_and(|(o, _)| o == app));
    sched::sleep_ms(1500); // the model is read after the window opens
    typed("Ce faci?\n");
    // RO65-1 (P6-679): while Kronos writes (its three gold squares at x 280, y 502 of the window), the question is only its
    // "TU" bubble: no text-coloured pixel on the input line (x 314.., y 528..560).
    let pixel = |x: usize, y: usize| gfx::console::with_console(|c| c.as_mut().and_then(|c| c.framebuffer().pixel(x, y)));
    let mut busy_frames = 0;
    let deadline = arch::x86_64::apic::ticks() + 60 * arch::x86_64::apic::HZ;
    while !text().contains("Raspuns: ") {
        assert!(arch::x86_64::apic::ticks() < deadline, "test kronos fereastra: primul raspuns nu ajunge in istoric");
        let (_, (wx, wy)) = ui::top_window().expect("test kronos fereastra: fara fereastra");
        if pixel(wx + 282, wy + 504) == Some(gold) {
            for y in (wy + 528..wy + 560).step_by(2) {
                for x in (wx + 314..wx + 760).step_by(2) {
                    assert!(pixel(x, y) != Some(ink), "test kronos fereastra: cat Kronos scrie, intrebarea e si in randul de scris ({}, {})", x - wx, y - wy);
                }
            }
            busy_frames += 1;
        }
        sched::sleep_ms(30);
    }
    assert!(busy_frames > 0, "test kronos fereastra: n-am prins fereastra cat Kronos scrie");
    serial_println!("test: kronos fereastra: cat Kronos scrie, randul de scris e gol (RO65-1) OK");
    typed("Spune ceva despre mere\n");
    // RO70-1 (hub e25-revizie-os T70): the window maximized while Kronos writes the second answer: the history held at
    // the question is broken again for the new width once; no draw reads it again from the disk (Kronos prints the count).
    let press_max = || {
        let (w, _, _) = ui::top_window_size().expect("test kronos fereastra: fara fereastra");
        let (_, (wx, wy)) = ui::top_window().expect("test kronos fereastra: fara fereastra");
        let (bx, by) = (wx - ui::server::BORDER + w + 2 * ui::server::BORDER - 16 - 3 - 20 + 8, wy - ui::server::TITLE_H + 3 + 8);
        for b in [0u8, 1, 0] {
            let (cx, cy) = ui::cursor().expect("test kronos fereastra: serverul grafic nu merge");
            push_mouse(MouseEvent { dx: (bx as isize - cx as isize) as i16, dy: (by as isize - cy as isize) as i16, buttons: b });
            sched::sleep_ms(80);
        }
    };
    wait_for("n-am prins al doilea raspuns cat Kronos scrie", 60, &|| {
        ui::top_window().is_some_and(|(_, (wx, wy))| pixel(wx + 282, wy + 504) == Some(gold))
    });
    press_max();
    wait_for("butonul de marire nu mareste fereastra cat Kronos scrie", 10, &|| ui::top_window_size().is_some_and(|s| s.2));
    wait_for("al doilea raspuns nu ajunge in istoric", 60, &|| text().matches("Raspuns: ").count() == 2);
    sched::sleep_ms(300);
    press_max();
    wait_for("a doua apasare nu aduce fereastra inapoi la 960 x 600", 10, &|| ui::top_window_size() == Some((960, 600, false)));
    sched::sleep_ms(500);
    serial_println!("test: kronos fereastra: marita cat Kronos scrie, inapoi dupa raspuns (RO70-1) OK");
    let h = text();
    assert!(h.starts_with("Intrebare: Ce faci?\nRaspuns: ") && h.contains("Intrebare: Spune ceva despre mere\nRaspuns: "), "test kronos fereastra: istoricul: {:?}", h);
    serial_println!("test: kronos fereastra: 2 intrebari tastate, 2 raspunsuri in istoric OK");
    sched::sleep_ms(500);
    serial_println!("KRONOS-FEREASTRA: captura");
    sched::sleep_ms(1500); // the harness saves the screen now
    // P6-686 (C-215 (A) item 3): Up / Down / Home / End scroll the history by bubbles; scrolled up, a cyan square at the
    // right end of the line over the input (x 934..942, y 500..508) says so. RO69-4: 8 short exchanges more on disk
    // (10 = 20 bubbles), so the window is full; Home stops where the oldest bubbles fill it, not at a single bubble.
    let mut more = alloc::string::String::new();
    for i in 1..=8 {
        more += &alloc::format!("Intrebare: q{}\nRaspuns: r{}\n\n", i, i);
    }
    let at = fs::size(hist).expect("test kronos fereastra: istoricul");
    fs::write(hist, at, more.as_bytes()).expect("test kronos fereastra: istoricul mai lung");
    let h = h + &more;
    let marked = || {
        let (_, (wx, wy)) = ui::top_window().expect("test kronos fereastra: fara fereastra");
        pixel(wx + 937, wy + 503) == Some(0x22D3EE)
    };
    assert!(!marked(), "test kronos fereastra: semnul de derulare inainte de Sus");
    for _ in 0..5 {
        push_key(Key::Up);
        sched::sleep_ms(150);
    }
    wait_for("Sus nu deruleaza istoricul", 10, &|| marked());
    serial_println!("KRONOS-FEREASTRA: derulat");
    sched::sleep_ms(1500); // the harness saves the screen now
    push_key(Key::Down);
    sched::sleep_ms(300);
    assert!(marked(), "test kronos fereastra: un Jos dupa 3 Sus a ajuns deja jos");
    push_key(Key::End);
    wait_for("End nu duce la cele noi", 10, &|| !marked());
    push_key(Key::Home);
    wait_for("Home nu urca la inceput", 10, &|| marked());
    sched::sleep_ms(300);
    // RO69-4: at Home no "^ N mai vechi" line (cyan, x 280.., y 52..60) and bubbles up the window (y 200..420), not one
    // bubble at the bottom.
    {
        let (_, (wx, wy)) = ui::top_window().expect("test kronos fereastra: fara fereastra");
        let any = |ys: core::ops::Range<usize>, xs: core::ops::Range<usize>, colors: &[u32]| {
            ys.step_by(2).any(|y| xs.clone().step_by(2).any(|x| pixel(wx + x, wy + y).is_some_and(|p| colors.contains(&p))))
        };
        assert!(!any(52..60, 280..700, &[0x22D3EE]), "test kronos fereastra: la Home se vede tot \"mai vechi deasupra\"");
        assert!(any(200..420, 280..944, &[0x14264D, 0x0D1A36]), "test kronos fereastra: la Home fereastra e goala deasupra (RO69-4)");
    }
    serial_println!("test: kronos fereastra: Home: cele mai vechi bule umplu fereastra (RO69-4) OK");
    push_key(Key::End);
    wait_for("End nu duce la cele noi (a doua oara)", 10, &|| !marked());
    serial_println!("test: kronos fereastra: Sus / Jos / Home / End deruleaza istoricul OK");
    // P6-706 (C-215 (A), the wheel): with the cursor over the history, two notches away from the user bring two older
    // bubbles (the cyan mark of the scroll), five towards the user go back to the newest (no mark); a turn over the
    // desktop's bar (no window under the cursor) changes nothing.
    {
        let (_, (wx, wy)) = ui::top_window().expect("test kronos fereastra: fara fereastra");
        assert!(ui::pointer(Some((wx + 600, wy + 300)), 0), "test kronos fereastra: cursorul pe istoric");
        input::push_wheel(2);
        wait_for("rotita spre inainte nu urca istoricul", 10, &|| marked());
        input::push_wheel(-5);
        wait_for("rotita spre tine nu duce la cele noi", 10, &|| !marked());
        let (_, h) = ui::screen_size().expect("test kronos fereastra: ecranul");
        assert!(ui::pointer(Some((wx + 600, h - 1)), 0), "test kronos fereastra: cursorul jos");
        input::push_wheel(3);
        sched::sleep_ms(400);
        assert!(!marked(), "test kronos fereastra: rotita in afara ferestrei a urcat istoricul");
        assert!(ui::pointer(Some((wx + 600, wy + 300)), 0), "test kronos fereastra: cursorul inapoi");
    }
    serial_println!("test: kronos fereastra: rotita mouse-ului deruleaza istoricul doar sub cursor OK");
    // "Sterge conversatia" (P6-660: x 16..248, y H-52..H-22 of the 960 x 600 window, at the bottom of the left column).
    let click = || {
        let (_, (sx, sy)) = ui::top_window().expect("test kronos fereastra: fara fereastra");
        let (cx, cy) = ui::cursor().expect("test kronos fereastra: serverul grafic nu merge");
        let (x, y) = (sx + 132, sy + 600 - 37);
        push_mouse(MouseEvent { dx: (x as isize - cx as isize) as i16, dy: (y as isize - cy as isize) as i16, buttons: 0 });
        push_mouse(MouseEvent { dx: 0, dy: 0, buttons: 1 });
        push_mouse(MouseEvent { dx: 0, dy: 0, buttons: 0 });
        sched::sleep_ms(600);
    };
    click();
    assert!(fs::read_all(hist).is_ok(), "test kronos fereastra: prima apasare a sters deja");
    click();
    wait_for("a doua apasare nu muta istoricul", 10, &|| fs::read_all(hist).is_err());
    let old = fs::read_all("/disk/kronos-fereastra-vechi-1.txt").unwrap_or_default();
    assert!(old == h.as_bytes(), "test kronos fereastra: istoricul mutat deoparte nu e acelasi");
    serial_println!("test: kronos fereastra: Sterge cere Sigur?, apoi muta istoricul deoparte OK");
    // P6-735 (C-220 (A)): every answer went by itself into the day's original file (`/disk/discutii/..-original.txt`);
    // after "Sterge", three new questions are a new discussion there (an empty line before them). Then: Ctrl+D leaves the
    // oldest undecided answer ("Unu?"), a click on "scoate" next to the newest ("Trei?") keeps it out, Ctrl+E + Ctrl+U +
    // a new answer corrects "Doi?". The corrected file holds exactly those two pairs, in the form of the hub's FORMA.md.
    {
        let dir = "/disk/discutii";
        for q in ["Unu?\n", "Doi?\n", "Trei?\n"] {
            let before = text().matches("Raspuns: ").count();
            typed(q);
            wait_for("raspunsul dupa Sterge nu ajunge in istoric", 60, &|| text().matches("Raspuns: ").count() == before + 1);
            sched::sleep_ms(400);
        }
        let names: alloc::vec::Vec<alloc::string::String> = fs::list(dir).expect("test kronos fereastra: /disk/discutii lipseste").into_iter().map(|(n, _)| n).collect();
        let orig = names.iter().find(|n| n.ends_with("-original.txt")).expect("test kronos fereastra: fara fisierul original");
        assert!(names.len() == 1 && orig.contains("_mic_q8_0_"), "test kronos fereastra: in /disk/discutii: {:?}", names);
        let read = |name: &str| alloc::string::String::from_utf8(fs::read_all(&alloc::format!("{}/{}", dir, name)).unwrap_or_default()).unwrap_or_default();
        let o = read(orig);
        let qs: alloc::vec::Vec<&str> = o.lines().filter_map(|l| l.strip_prefix("Întrebare: ")).collect();
        assert!(o.starts_with("Discuții cu Kronos · ") && qs == ["Ce faci?", "Spune ceva despre mere", "Unu?", "Doi?", "Trei?"], "test kronos fereastra: originalul: {:?}", o);
        assert!(o.matches("\n\n").count() == 1 && o.contains("\n\nÎntrebare: Unu?\nRăspuns:"), "test kronos fereastra: originalul nu are o linie goala doar inaintea discutiei noi: {:?}", o);
        serial_println!("test: kronos fereastra: fiecare raspuns e singur in originalul zilei, o discutie noua dupa Sterge (P6-735) OK");
        push_key(Key::Ctrl('d'));
        sched::sleep_ms(600);
        // The newest answer's gold "KRONOS" label is the lowest gold in x 280..330 above the input; "scoate" starts
        // 204 px right of the label, on its line.
        let (_, (wx, wy)) = ui::top_window().expect("test kronos fereastra: fara fereastra");
        let label = (52..500).rev().find(|&y| (280..330).any(|x| pixel(wx + x, wy + y) == Some(gold))).expect("test kronos fereastra: eticheta KRONOS");
        let (cx, cy) = ui::cursor().expect("test kronos fereastra: serverul grafic nu merge");
        let (x, y) = (wx + 280 + 204 + 12, wy + label - 3);
        push_mouse(MouseEvent { dx: (x as isize - cx as isize) as i16, dy: (y as isize - cy as isize) as i16, buttons: 0 });
        push_mouse(MouseEvent { dx: 0, dy: 0, buttons: 1 });
        push_mouse(MouseEvent { dx: 0, dy: 0, buttons: 0 });
        sched::sleep_ms(600);
        push_key(Key::Ctrl('e'));
        sched::sleep_ms(300);
        // RO84-5: Ctrl+L while the answer is written again does not open the list (Enter there would close this window
        // and lose the text); the keys below still write the correction.
        let (me, _) = ui::top_window().expect("test kronos fereastra: fara fereastra");
        push_key(Key::Ctrl('l'));
        sched::sleep_ms(400);
        assert!(ui::top_window().is_some_and(|(o, _)| o == me), "test kronos fereastra: Ctrl+L in mijlocul indreptarii a schimbat fereastra");
        push_key(Key::Ctrl('u'));
        sched::sleep_ms(200);
        typed("Doi e un numar.\n");
        sched::sleep_ms(600);
        let names: alloc::vec::Vec<alloc::string::String> = fs::list(dir).unwrap_or_default().into_iter().map(|(n, _)| n).collect();
        let fixed = names.iter().find(|n| n.ends_with("-indreptat.txt")).expect("test kronos fereastra: fara fisierul indreptat");
        assert!(*fixed == orig.replace("-original.txt", "-indreptat.txt"), "test kronos fereastra: numele: {:?}", names);
        let h = text();
        let a1 = h.split("Intrebare: Unu?\nRaspuns: ").nth(1).and_then(|r| r.split("\n\n").next()).unwrap_or("");
        let f = read(fixed);
        let body = f.split_once('\n').map(|(_, b)| b).unwrap_or("");
        // RO84-3: "scoate" writes its pair with an empty answer, in the order of the decisions (FORMA.md: "scoasa prin
        // raspuns gol"), so a pair missing from the corrected file means "not decided".
        let want = alloc::format!("Întrebare: Unu?\n{}\nÎntrebare: Trei?\nRăspuns:\nÎntrebare: Doi?\nRăspuns: Doi e un numar.\n", alloc::format!("Răspuns: {}", a1).trim_end());
        assert!(f.starts_with("Discuții cu Kronos · ") && f.lines().next().is_some_and(|l| l.ends_with("indreptat de Adrian")) && body == want, "test kronos fereastra: fisierul indreptat: {:?} (astept dupa titlu {:?})", f, want);
        // The original was only added to: still the same five pairs.
        assert!(read(orig) == o, "test kronos fereastra: originalul s-a schimbat dupa indreptare");
        serial_println!("test: kronos fereastra: Ctrl+D lasa, clic pe scoate, Ctrl+E indreapta: fisierul indreptat are doar ce a hotarat omul, scoate cu raspunsul gol (P6-735, RO84-3) OK");
    }
    // P6-688 (C-215 (A) item 5): the window is resizable. The maximize button (left of the close one) fills the screen
    // and Kronos draws again at that size ("Trimite" at the new bottom-right); a second press puts it back at 960 x 600;
    // the bottom-right corner dragged by (-200, -100) gives 760 x 500, and further down it stops at 2/3 = 640 x 400.
    use ui::server::{BORDER, TITLE_H};
    let mouse_to = |x: usize, y: usize, buttons: u8| {
        let (cx, cy) = ui::cursor().expect("test kronos fereastra: serverul grafic nu merge");
        push_mouse(MouseEvent { dx: (x as isize - cx as isize) as i16, dy: (y as isize - cy as isize) as i16, buttons });
        sched::sleep_ms(80);
    };
    let size = || ui::top_window_size().expect("test kronos fereastra: fara fereastra");
    // "Trimite" (x w-124.., y h-76.., cyan) where the window's size says it is: Kronos has drawn at that size.
    let send_drawn = || {
        let (w, h, _) = size();
        let (_, (wx, wy)) = ui::top_window().expect("test kronos fereastra: fara fereastra");
        pixel(wx + w - 124 + 3, wy + h - 76 + 2) == Some(0x22D3EE) && pixel(wx + w - 124 + 3, wy + h - 76 - 6) != Some(0x22D3EE)
    };
    let max_button = || {
        let (w, _, _) = size();
        let (_, (wx, wy)) = ui::top_window().expect("test kronos fereastra: fara fereastra");
        let (ox, oy) = (wx - BORDER, wy - TITLE_H);
        (ox + w + 2 * BORDER - 16 - 3 - 20 + 8, oy + 3 + 8)
    };
    assert!(size() == (960, 600, false), "test kronos fereastra: marimea de pornire {:?}", size());
    let (sw, _) = ui::screen_size().expect("test kronos fereastra: fara ecran");
    let (bx, by) = max_button();
    mouse_to(bx, by, 0);
    mouse_to(bx, by, 1);
    mouse_to(bx, by, 0);
    wait_for("butonul de marire nu mareste fereastra", 10, &|| size().2 && size().0 == sw - 2 * BORDER);
    wait_for("Kronos nu deseneaza la marimea noua", 10, &|| send_drawn());
    serial_println!("KRONOS-FEREASTRA: marita");
    sched::sleep_ms(1500); // the harness saves the screen now
    // RO70-3 (hub e25-revizie-os T70): a maximized window is not dragged by its title bar (it stays whole on the screen).
    let before = (size(), ui::top_window().expect("test kronos fereastra: fara fereastra").1);
    let (_, (wx, wy)) = ui::top_window().expect("test kronos fereastra: fara fereastra");
    let (tx, ty) = (wx + 200, wy - TITLE_H + 8);
    mouse_to(tx, ty, 0);
    mouse_to(tx, ty, 1);
    for k in 1..=4 {
        mouse_to(tx + 40 * k, ty + 30 * k, 1);
    }
    mouse_to(tx + 160, ty + 120, 0);
    sched::sleep_ms(300);
    let after = (size(), ui::top_window().expect("test kronos fereastra: fara fereastra").1);
    assert!(before == after, "test kronos fereastra: fereastra marita trasa de bara: {:?} -> {:?}", before, after);
    serial_println!("test: kronos fereastra: fereastra marita nu se trage de bara (RO70-3) OK");
    let (bx, by) = max_button();
    mouse_to(bx, by, 0);
    mouse_to(bx, by, 1);
    mouse_to(bx, by, 0);
    wait_for("a doua apasare nu aduce fereastra inapoi la 960 x 600", 10, &|| size() == (960, 600, false));
    wait_for("Kronos nu deseneaza inapoi la 960 x 600", 10, &|| send_drawn());
    let corner = || {
        let (w, h, _) = size();
        let (_, (wx, wy)) = ui::top_window().expect("test kronos fereastra: fara fereastra");
        (wx + w + BORDER - 5, wy + h + BORDER - 5)
    };
    let drag_corner = |dx: isize, dy: isize| {
        let (gx, gy) = corner();
        mouse_to(gx, gy, 0);
        mouse_to(gx, gy, 1);
        for k in 1..=4isize {
            mouse_to((gx as isize + dx * k / 4) as usize, (gy as isize + dy * k / 4) as usize, 1);
        }
        let (ex, ey) = ((gx as isize + dx) as usize, (gy as isize + dy) as usize);
        mouse_to(ex, ey, 0);
    };
    drag_corner(-200, -100);
    wait_for("coltul tras nu face fereastra 760 x 500", 10, &|| size() == (760, 500, false));
    wait_for("Kronos nu deseneaza la 760 x 500", 10, &|| send_drawn());
    drag_corner(-300, -300);
    wait_for("coltul tras mai jos de 2/3 nu se opreste la 640 x 400", 10, &|| size() == (640, 400, false));
    wait_for("Kronos nu deseneaza la 640 x 400", 10, &|| send_drawn());
    serial_println!("KRONOS-FEREASTRA: mica");
    sched::sleep_ms(1500); // the harness saves the screen now
    // RO70-2 (hub e25-revizie-os T70): the corner dragged by 200 moves of 1 px (+1, +1), button held: the contents get a
    // new canvas only every 8 px on the way (at most 200 / 8 + 1, not 200), and the exact 840 x 600 when it is let go.
    {
        let (gx, gy) = corner();
        mouse_to(gx, gy, 0);
        mouse_to(gx, gy, 1);
        let made = ui::server::resized_total();
        for _ in 0..200 {
            push_mouse(MouseEvent { dx: 1, dy: 1, buttons: 1 });
            sched::sleep_ms(5);
        }
        sched::sleep_ms(200);
        let on_the_way = ui::server::resized_total() - made;
        push_mouse(MouseEvent { dx: 0, dy: 0, buttons: 0 });
        wait_for("coltul tras cu 200 de pasi de 1 px nu face fereastra 840 x 600", 10, &|| size() == (840, 600, false));
        wait_for("Kronos nu deseneaza la 840 x 600", 10, &|| send_drawn());
        let all = ui::server::resized_total() - made;
        serial_println!("kronos: fereastra: 200 de miscari de 1 px pe colt: {} panze noi pe drum, {} cu eliberarea (RO70-2)", on_the_way, all);
        assert!((2..=26).contains(&all), "test kronos fereastra: 200 de miscari de 1 px au facut {} panze noi (RO70-2)", all);
    }
    serial_println!("test: kronos fereastra: coltul tras in pasi de 1 px: o panza noua la 8 px, marimea exacta la eliberare (RO70-2) OK");
    // RO74-1 (hub e25-revizie-os T74): the corner pulled 300 px above the smallest height (the height stays at its
    // minimum), then 200 moves of 1 px to the right, button held: the 8 px step is measured on the size the window can
    // take, so still about one canvas per 8 px (before: the height's gap to the cursor kept every move above the step).
    {
        let (gx, gy) = corner();
        mouse_to(gx, gy, 0);
        mouse_to(gx, gy, 1);
        let made = ui::server::resized_total();
        push_mouse(MouseEvent { dx: 0, dy: -300, buttons: 1 });
        sched::sleep_ms(80);
        for _ in 0..200 {
            push_mouse(MouseEvent { dx: 1, dy: 0, buttons: 1 });
            sched::sleep_ms(5);
        }
        sched::sleep_ms(200);
        let on_the_way = ui::server::resized_total() - made;
        push_mouse(MouseEvent { dx: 0, dy: 0, buttons: 0 });
        let (_, (wx, _)) = ui::top_window().expect("test kronos fereastra: fara fereastra");
        let ew = (840 + 200).min(sw - wx - BORDER);
        wait_for("coltul tras sub inaltimea minima nu se opreste la 400", 10, &|| size() == (ew, 400, false));
        wait_for("Kronos nu deseneaza sub inaltimea minima", 10, &|| send_drawn());
        let all = ui::server::resized_total() - made;
        serial_println!("kronos: fereastra: sub inaltimea minima, 200 de miscari de 1 px: {} panze noi pe drum, {} cu eliberarea (RO74-1)", on_the_way, all);
        assert!((2..=28).contains(&all), "test kronos fereastra: sub inaltimea minima 200 de miscari au facut {} panze noi (RO74-1)", all);
    }
    serial_println!("test: kronos fereastra: coltul tras sub inaltimea minima: tot o panza noua la 8 px (RO74-1) OK");
    serial_println!("test: kronos fereastra: marire, inapoi la 960 x 600, coltul tras (760 x 500, cel mult 640 x 400) OK");
    push_key(Key::Escape);
    assert!(proc::wait(app) == 0, "test kronos fereastra: Esc nu inchide cu 0");
    // The launcher's way in: kronos-chat starts `kronos --fereastra` (its window opens before the model is looked for).
    let chat = proc::spawn_path("/bin/kronos-chat", &["kronos-chat"]).expect("test kronos fereastra: /bin/kronos-chat");
    assert!(proc::wait(chat) == 0, "test kronos fereastra: kronos-chat nu porneste kronos");
    let started = || proc::list().into_iter().find(|(id, n)| n == "kronos" && *id != app).map(|(id, _)| id);
    sched::sleep_ms(2000);
    if let Some(id) = started() {
        proc::kill(id);
        proc::wait(id);
    }
    // P6-678: the menu's "Modele Kronos" (kronos-modele) = `kronos --fereastra-modele`: the window opens with the list of the
    // models; Esc goes back to the chat, a second Esc closes it.
    // P6-734: the model is named (as the P6-711 part does). Without --model Kronos takes "the first .kgr" of /disk/kronos,
    // and mcopy copies in the host's readdir order (P6-387): on the CI runner of run 53020147699 that was mini-f32.kgr (no
    // real tokenizer), Kronos did not start and the list never came. The launcher's way (kronos-modele) is checked below.
    let list = proc::spawn_path("/bin/kronos", &["kronos", "--dosar", "/disk/kronos", "--model", "/disk/kronos/mic_q8_0.kgr", "--istoric", hist, "--fereastra-modele"]).expect("test kronos fereastra: /bin/kronos");
    wait_for("fereastra cu lista de modele nu se deschide", 30, &|| ui::top_window().is_some_and(|(o, _)| o == list));
    // The model is read after the window opens, then the list is drawn. P6-731: wait for the list itself (its gold bar on
    // the chosen row) instead of a fixed 2.5 s: on the loaded TUF bench the model was still loading when Esc came.
    let list_shown = || {
        ui::top_window().is_some_and(|(o, (wx, wy))| o == list && (0..18).any(|k| pixel(wx + 281, wy + 88 + 16 * k) == Some(gold)))
    };
    wait_for("lista de modele nu apare pe ecran (bara aurie)", 60, &list_shown);
    serial_println!("KRONOS-FEREASTRA: lista de modele");
    sched::sleep_ms(1500);
    push_key(Key::Escape);
    sched::sleep_ms(300);
    assert!(ui::top_window().is_some_and(|(o, _)| o == list), "test kronos fereastra: Esc pe lista a inchis fereastra");
    push_key(Key::Escape);
    assert!(proc::wait(list) == 0, "test kronos fereastra: fereastra cu lista nu iese cu 0");
    let modele = proc::spawn_path("/bin/kronos-modele", &["kronos-modele"]).expect("test kronos fereastra: /bin/kronos-modele");
    assert!(proc::wait(modele) == 0, "test kronos fereastra: kronos-modele nu porneste kronos");
    sched::sleep_ms(2000);
    if let Some(id) = started() {
        proc::kill(id);
        proc::wait(id);
    }
    serial_println!("test: kronos fereastra: Modele Kronos deschide lista, Esc inapoi la chat OK");
    // P6-711 (C-215 (A) item 7): in the list of models, the wheel and the mouse choose. A copy of the tiny model in a folder
    // of /disk/antrenare (the trained models, listed after /disk/kronos and /usb/kronos) makes sure the last row is not the
    // model in use. The gold bar (x 280..283 of the window, rows 16 px from y 83) shows the chosen row: the wheel towards
    // the user takes it to the last row, one notch away moves it up one row; a click on another row only chooses it (the
    // window stays), a click on the chosen row opens it as Enter does (a new Kronos window, this one leaves with 0).
    // RO83-1 (hub e25-revizie-os T83): since P6-734 /disk/kronos keeps only mic_q8_0.kgr, so with one copy the list had
    // 2 rows and "a click on another row" (last - 1) fell on the model in use. Two copies (yy, zz) keep last - 1 a model
    // that is not in use, and the wheel makes more than one step between rows.
    {
        let copies = ["/disk/antrenare/lista-proba/yy_q8_0.kgr", "/disk/antrenare/lista-proba/zz_q8_0.kgr"];
        let _ = fs::create_dirs("/disk/antrenare/lista-proba");
        let bytes = fs::read_all("/disk/kronos/mic_q8_0.kgr").expect("test kronos fereastra: modelul mic");
        for copy in copies {
            let _ = fs::remove(copy);
            fs::create(copy, fs::Kind::File).expect("test kronos fereastra: copia modelului");
            fs::write(copy, 0, &bytes).expect("test kronos fereastra: copia modelului");
        }
        let list = proc::spawn_path("/bin/kronos", &["kronos", "--dosar", "/disk/kronos", "--model", "/disk/kronos/mic_q8_0.kgr", "--istoric", hist, "--fereastra-modele"]).expect("test kronos fereastra: /bin/kronos");
        wait_for("fereastra cu lista de modele nu se deschide (P6-711)", 30, &|| ui::top_window().is_some_and(|(o, _)| o == list));
        sched::sleep_ms(2500);
        let gold_row = || {
            let (_, (wx, wy)) = ui::top_window()?;
            (0..18).find(|k| pixel(wx + 281, wy + 88 + 16 * k) == Some(gold))
        };
        wait_for("lista nu arata randul ales (bara aurie)", 10, &|| gold_row().is_some());
        let (_, (wx, wy)) = ui::top_window().expect("test kronos fereastra: fara fereastra");
        assert!(ui::pointer(Some((wx + 600, wy + 120)), 0), "test kronos fereastra: cursorul pe lista");
        let first = gold_row().unwrap();
        input::push_wheel(-20);
        wait_for("rotita spre tine nu duce la ultimul model", 10, &|| gold_row().is_some_and(|r| r > first));
        sched::sleep_ms(300);
        let last = gold_row().unwrap();
        assert!(last >= first + 2, "test kronos fereastra: lista are prea putine randuri ({} -> {}; RO83-1)", first, last);
        serial_println!("kronos: fereastra: lista de modele: randul ales {} -> ultimul {} (RO83-1)", first + 1, last + 1);
        input::push_wheel(1);
        wait_for("o treapta a rotitei nu urca un rand", 10, &|| gold_row() == Some(last - 1));
        input::push_wheel(-1);
        wait_for("o treapta a rotitei nu coboara un rand", 10, &|| gold_row() == Some(last));
        serial_println!("test: kronos fereastra: lista de modele: rotita muta modelul ales cate un rand OK");
        let click_row = |k: usize| {
            let (_, (wx, wy)) = ui::top_window().expect("test kronos fereastra: fara fereastra");
            assert!(ui::pointer(Some((wx + 600, wy + 88 + 16 * k)), 0), "test kronos fereastra: cursorul pe rand");
            sched::sleep_ms(80);
            assert!(ui::pointer(Some((wx + 600, wy + 88 + 16 * k)), 1), "test kronos fereastra: apasarea");
            assert!(ui::pointer(Some((wx + 600, wy + 88 + 16 * k)), 0), "test kronos fereastra: eliberarea");
        };
        click_row(last - 1);
        wait_for("clicul pe alt rand nu il alege", 10, &|| gold_row() == Some(last - 1));
        sched::sleep_ms(500);
        assert!(ui::top_window().is_some_and(|(o, _)| o == list), "test kronos fereastra: clicul pe un rand neales a deschis modelul");
        click_row(last);
        wait_for("clicul pe ultimul rand nu il alege", 10, &|| gold_row() == Some(last));
        sched::sleep_ms(300);
        click_row(last);
        assert!(proc::wait(list) == 0, "test kronos fereastra: clicul pe randul ales nu deschide modelul (fereastra nu iese cu 0)");
        let opened = || proc::list().into_iter().find(|(id, n)| n == "kronos" && *id != list && *id != app).map(|(id, _)| id);
        wait_for("modelul ales nu porneste o fereastra noua", 10, &|| opened().is_some());
        let id = opened().unwrap();
        sched::sleep_ms(2000);
        proc::kill(id);
        proc::wait(id);
        for copy in copies {
            let _ = fs::remove(copy);
        }
    }
    serial_println!("test: kronos fereastra: lista de modele: clic alege, clic pe cel ales il deschide (P6-711) OK");
    // RO75-1 (hub e25-revizie-os T75): in a narrow window a long path is cut so that it ends 2 characters (12 px) left of
    // the model's size. A copy of the tiny model with a 60-character name is the last row; the window is brought to
    // 640 x 400 with its corner (right = 624, the size at 614 - 6 n); on the chosen row (text colour) no point of text
    // in the 11 px left of the size (before: the path ran up to 2 px from it), and the cut path reaches close to them.
    {
        let copy = "/disk/antrenare/lista-proba/model_antrenat_cu_un_nume_foarte_lung_pentru_proba_RO75.kgr";
        let _ = fs::create_dirs("/disk/antrenare/lista-proba");
        let _ = fs::remove(copy);
        let bytes = fs::read_all("/disk/kronos/mic_q8_0.kgr").expect("test kronos fereastra: modelul mic");
        fs::create(copy, fs::Kind::File).expect("test kronos fereastra: copia cu nume lung");
        fs::write(copy, 0, &bytes).expect("test kronos fereastra: copia cu nume lung");
        // The size label as the list writes it (`size_label`): its characters, 6 px each.
        let n = bytes.len() as u64;
        let label = if n >= 1 << 20 { alloc::format!("{} MiB", (n + (1 << 19)) >> 20) } else { alloc::format!("{} KiB", (n + 512) >> 10) };
        let list = proc::spawn_path("/bin/kronos", &["kronos", "--dosar", "/disk/kronos", "--model", "/disk/kronos/mic_q8_0.kgr", "--istoric", hist, "--fereastra-modele"]).expect("test kronos fereastra: /bin/kronos");
        wait_for("fereastra cu lista de modele nu se deschide (RO75-1)", 30, &|| ui::top_window().is_some_and(|(o, _)| o == list));
        sched::sleep_ms(2500);
        drag_corner(-400, -300);
        wait_for("coltul tras nu face lista 640 x 400 (RO75-1)", 10, &|| size() == (640, 400, false));
        let gold_row = || {
            let (_, (wx, wy)) = ui::top_window()?;
            (0..13).find(|k| pixel(wx + 281, wy + 88 + 16 * k) == Some(gold))
        };
        wait_for("lista mica nu arata randul ales (RO75-1)", 10, &|| gold_row().is_some());
        let (_, (wx, wy)) = ui::top_window().expect("test kronos fereastra: fara fereastra");
        assert!(ui::pointer(Some((wx + 400, wy + 120)), 0), "test kronos fereastra: cursorul pe lista");
        let first = gold_row().unwrap();
        input::push_wheel(-20);
        wait_for("rotita spre tine nu duce la ultimul model (RO75-1)", 10, &|| gold_row().is_some_and(|r| r > first));
        sched::sleep_ms(500);
        let k = gold_row().unwrap();
        let (_, (wx, wy)) = ui::top_window().expect("test kronos fereastra: fara fereastra");
        let size_x = 640 - 16 - 10 - 6 * label.len();
        let lit = |from: usize, to: usize| (from..to).filter(|&x| (0..8).any(|dy| pixel(wx + x, wy + 86 + 16 * k + dy) == Some(ink))).count();
        let gap = lit(size_x - 11, size_x);
        let tail = lit(size_x - 40, size_x - 11);
        let size_lit = lit(size_x, size_x + 6 * label.len());
        serial_println!("kronos: fereastra: lista la 640 x 400, randul {}: marimea \"{}\" la x {}; coloane cu text: {} in cele 11 px dinainte, {} in cele 29 dinaintea lor, {} in marime (RO75-1)", k + 1, label, size_x, gap, tail, size_lit);
        assert!(size_lit > 0, "test kronos fereastra: marimea modelului nu e la x {} (RO75-1)", size_x);
        assert!(tail > 0, "test kronos fereastra: calea lunga nu ajunge langa marime (RO75-1)");
        assert!(gap == 0, "test kronos fereastra: calea lunga ajunge la {} coloane de marime (RO75-1)", gap);
        push_key(Key::Escape);
        sched::sleep_ms(300);
        push_key(Key::Escape);
        assert!(proc::wait(list) == 0, "test kronos fereastra: lista mica nu iese cu 0 (RO75-1)");
        let _ = fs::remove(copy);
    }
    serial_println!("test: kronos fereastra: lista de modele la 640 x 400: calea lunga se opreste la 12 px de marime (RO75-1) OK");
    // P6-691 (C-215 (B)): the menu's "Rezuma un document" (kronos-rezuma) asks for the document first: only the documents
    // Kronos reads are listed (the picture is not), the first one is chosen, Down chooses the next, Enter gives it to
    // `kronos --rezuma=` and the chooser leaves; Kronos's summary window opens and Esc closes it with 0 (summary made).
    let _ = fs::create_dirs("/disk/rezuma-proba/sub");
    for f in ["a-nota.md", "poza.png", "scrisoare.txt"] {
        let path = alloc::format!("/disk/rezuma-proba/{}", f);
        let _ = fs::remove(&path);
        fs::create(&path, fs::Kind::File).expect("test kronos fereastra: un fisier de proba");
    }
    fs::write("/disk/rezuma-proba/a-nota.md", 0, b"O nota scurta despre proiect.\n").expect("test kronos fereastra: a-nota.md");
    fs::write("/disk/rezuma-proba/poza.png", 0, b"nu e document").expect("test kronos fereastra: poza.png");
    fs::write("/disk/rezuma-proba/scrisoare.txt", 0, b"Draga Adrian, sistemul porneste singur. Kronos raspunde pe procesor. Meniul are acum categoria lui. Rezumatul se face din meniu.\n").expect("test kronos fereastra: scrisoare.txt");
    let pick = proc::spawn_path("/bin/kronos-rezuma", &["kronos-rezuma", "/disk/rezuma-proba/"]).expect("test kronos fereastra: /bin/kronos-rezuma");
    wait_for("fereastra Rezuma un document nu se deschide", 30, &|| ui::top_window().is_some_and(|(o, _)| o == pick));
    sched::sleep_ms(800);
    serial_println!("KRONOS-FEREASTRA: alege documentul");
    sched::sleep_ms(1000);
    push_key(Key::Down);
    sched::sleep_ms(200);
    push_key(Key::Enter);
    assert!(proc::wait(pick) == 0, "test kronos fereastra: kronos-rezuma nu iese cu 0 dupa Enter");
    let summary = || proc::list().into_iter().find(|(id, n)| n == "kronos" && *id != app && *id != list).map(|(id, _)| id);
    wait_for("kronos --rezuma= nu porneste", 10, &|| summary().is_some());
    let sid = summary().unwrap();
    wait_for("fereastra rezumatului nu se deschide", 30, &|| ui::top_window().is_some_and(|(o, _)| o == sid));
    sched::sleep_ms(4000);
    push_key(Key::Escape);
    assert!(proc::wait(sid) == 0, "test kronos fereastra: rezumatul lui scrisoare.txt nu s-a facut");
    serial_println!("test: kronos fereastra: Rezuma un document: alegatorul, Enter, rezumatul in fereastra lui Kronos OK");
    // RO70-4 (hub e25-revizie-os T70): a folder whose list of names is over the first 32 KiB (600 reports of 59 bytes
    // = ~37 KiB) shows all 600 documents: the list is read again with more room, not cut without a sign.
    let _ = fs::create_dirs("/disk/rezuma-mare");
    for k in 0..600 {
        let path = alloc::format!("/disk/rezuma-mare/raport-noapte-{:03}-lista-automata-de-pe-workstation-rtx.txt", k);
        if fs::read_all(&path).is_err() {
            fs::create(&path, fs::Kind::File).expect("test kronos fereastra: un raport de proba");
        }
    }
    let big = proc::spawn_path("/bin/kronos-rezuma", &["kronos-rezuma", "/disk/rezuma-mare/"]).expect("test kronos fereastra: /bin/kronos-rezuma");
    wait_for("fereastra Rezuma un document (dosarul mare) nu se deschide", 30, &|| ui::top_window().is_some_and(|(o, _)| o == big));
    sched::sleep_ms(800);
    push_key(Key::Escape);
    assert!(proc::wait(big) == 0, "test kronos fereastra: kronos-rezuma pe dosarul mare nu iese cu 0 la Esc");
    serial_println!("test: kronos fereastra: Rezuma un document: un dosar cu 600 de rapoarte (peste 32 KiB de nume) le arata pe toate (RO70-4) OK");
    // P6-695 (C-215 (B)): the menu's "Antrenare Kronos" (kronos-antrenare) only reads: first with no checkpoint on the
    // disk (it says so), then with a small #513 checkpoint planted at its place (step 40 of 100, not the run's end):
    // the window shows the step, "NU e la capat" and the loss; `r` reads again; the file is the same byte for byte
    // after, and no agreement file is written; Esc closes with 0.
    let ck = drivers::gpu_i14::CKPT_513_PATH;
    let ck_dir = ck.rsplit_once('/').map_or("", |(d, _)| d);
    let _ = fs::remove(ck);
    let empty = proc::spawn_path("/bin/kronos-antrenare", &["kronos-antrenare"]).expect("test kronos fereastra: /bin/kronos-antrenare");
    wait_for("fereastra Antrenare nu se deschide", 30, &|| ui::top_window().is_some_and(|(o, _)| o == empty));
    sched::sleep_ms(4000);
    push_key(Key::Escape);
    assert!(proc::wait(empty) == 0, "test kronos fereastra: kronos-antrenare fara punct nu iese cu 0");
    let _ = fs::create_dirs(ck_dir);
    let meta: alloc::vec::Vec<(alloc::string::String, alloc::string::String)> = [
        ("fel", drivers::gpu_i14::CKPT_513_KIND),
        ("pas", "40"),
        ("semnatura", "proba fereastra; pasi 100"),
        ("pierdere_ultima", "3.2109"),
    ]
    .iter()
    .map(|(k, v)| (alloc::string::String::from(*k), alloc::string::String::from(*v)))
    .collect();
    let planted = shell::punct_control::Checkpoint { meta, tensors: alloc::vec![(alloc::string::String::from("w"), alloc::vec![0.5f32; 64])] };
    shell::punct_control::save(ck, &planted).expect("test kronos fereastra: punctul de proba");
    let before = fs::read_all(ck).expect("test kronos fereastra: punctul de proba citit");
    let shells_before = term::opened_total();
    let reader = proc::spawn_path("/bin/kronos-antrenare", &["kronos-antrenare"]).expect("test kronos fereastra: /bin/kronos-antrenare");
    wait_for("fereastra Antrenare nu se deschide", 30, &|| ui::top_window().is_some_and(|(o, _)| o == reader));
    sched::sleep_ms(4000);
    serial_println!("KRONOS-ANTRENARE: captura");
    sched::sleep_ms(1000);
    push_key(Key::Char('r'));
    sched::sleep_ms(4000);
    push_key(Key::Char('r'));
    sched::sleep_ms(4000);
    // RO71-1 (hub e25-revizie-os T71): three reads (the first and two `r`) use the window's one shell.
    let shells = term::opened_total() - shells_before;
    serial_println!("kronos-antrenare: 3 citiri, {} shell-uri deschise (RO71-1)", shells);
    assert!(shells == 1, "test kronos fereastra: kronos-antrenare a deschis {} shell-uri pentru 3 citiri", shells);
    push_key(Key::Escape);
    assert!(proc::wait(reader) == 0, "test kronos fereastra: kronos-antrenare nu iese cu 0");
    assert!(fs::read_all(ck).ok() == Some(before), "test kronos fereastra: kronos-antrenare a schimbat punctul");
    assert!(fs::kind(&alloc::format!("{}/acord-punct-nou.txt", ck_dir)).is_err(), "test kronos fereastra: kronos-antrenare a scris un acord");
    let _ = fs::remove(ck);
    serial_println!("test: kronos fereastra: Antrenare Kronos: doar citeste punctul (pasul, capatul, pierderea), nimic scris OK");
    // P6-566: without a model the window stays, says why, and Esc closes it.
    let none = proc::spawn_path("/bin/kronos", &["kronos", "--dosar", "/disk/fara-model", "--fereastra"]).expect("test kronos fereastra: /bin/kronos");
    wait_for("fereastra fara model nu se deschide", 30, &|| ui::top_window().is_some_and(|(o, _)| o == none));
    sched::sleep_ms(1500);
    assert!(ui::top_window().is_some_and(|(o, _)| o == none), "test kronos fereastra: fara model, fereastra a disparut fara mesaj");
    serial_println!("KRONOS-FEREASTRA: fara model");
    sched::sleep_ms(1500);
    push_key(Key::Escape);
    assert!(proc::wait(none) == 4, "test kronos fereastra: fara model trebuia codul 4");
    serial_println!("test: kronos fereastra: fara model, motivul ramane pe ecran pana la Esc OK");
    serial_println!("test: kronos fereastra OK");
}

/// P6-TUF-41 step 3: each copy goes to the panel on TUF too (`panou.py --test-copii`, 10.0.2.2:18463), never with the
/// vault in it; the panel checks it and answers its sum. `tuf = "nu"` keeps it on the stick; a key the panel does not
/// know is refused there while the stick's copy is still made.
#[cfg(feature = "test-copii-tuf")]
fn test_copies_tuf() {
    use shell::copii;
    let put = |path: &str, data: &[u8]| {
        let _ = fs::remove(path);
        fs::create(path, fs::Kind::File).expect("test copii-tuf: fisier");
        assert!(fs::write(path, 0, data) == Ok(data.len()), "test copii-tuf: scriere {}", path);
    };
    for d in ["/disk/documente", "/disk/config", "/disk/hub"] {
        let _ = fs::create(d, fs::Kind::Dir);
    }
    put("/disk/documente/a.txt", b"pe TUF");
    let big: alloc::vec::Vec<u8> = (0..1536 * 1024u32).map(|i| (i.wrapping_mul(2654435761) >> 11) as u8).collect();
    put("/disk/documente/mare.bin", &big); // more than one piece of 1 MiB
    put("/disk/seif.cus", b"CYBSEIF1 seiful nu pleaca de pe stick");
    put("/disk/hub/copii.cheie", b"cheie-de-test-copii-cyber-universe-0123456789");
    put("/disk/hub/panou.conf", b"# test\nadresa = 10.0.2.2:18463\n");
    put("/disk/config/copii.toml", b"pastreaza = 7\n");
    assert!(net::wait_ready(5000), "test copii-tuf: DHCP nu a dat nicio adresa");
    for i in 0..3 {
        let line = copii::make().expect("test copii-tuf: copia");
        serial_println!("{}", line);
        assert!(line.contains("pe TUF: trimisa si verificata"), "test copii-tuf: copia {}: {}", i, line);
    }
    // The stick's copies keep the vault; TUF's do not (the panel refuses one that has it).
    let first = copii::names().into_iter().next().unwrap();
    let r = copii::command(&["trimite", &first]);
    assert!(r.contains("panoul a refuzat") && r.contains("seif.cus"), "test copii-tuf: copia cu seif trimisa: {}", r);
    serial_println!("test: copii-tuf: 3 copii trimise si verificate pe TUF, fara seif; cea cu seif refuzata OK");
    put("/disk/config/copii.toml", b"pastreaza = 7\ntuf = \"nu\"\n");
    let line = copii::make().expect("test copii-tuf: copia doar pe stick");
    assert!(!line.contains("pe TUF"), "test copii-tuf: tuf = nu: {}", line);
    put("/disk/config/copii.toml", b"pastreaza = 7\n");
    put("/disk/hub/copii.cheie", b"alta-cheie-alta-cheie-alta-cheie-alta-00");
    let line = copii::make().expect("test copii-tuf: copia cu alta cheie (pe stick merge)");
    assert!(line.contains("pe TUF: NU (panoul a raspuns 403"), "test copii-tuf: cheie straina: {}", line);
    serial_println!("test: copii-tuf: tuf = nu ramane pe stick; o cheie pe care TUF nu o stie e refuzata acolo, copia de pe stick ramane OK");
    serial_println!("test: copii-tuf OK");
}

/// P6-TUF-47 (coada #45), scenario `sanatate`: the health report. Its rows on the test machine (a disk, no stick, the
/// network from QEMU's DHCP, a crash report left on the disk), the signature against the panel's, the text in
/// `/etc/sanatate.txt`, then `sanatate trimite` to the test panel on TUF (10.0.2.2:18464, tools/before-sanatate.sh):
/// 200 with the right key, 403 with another; tools/after-sanatate.sh reads what the panel kept.
#[cfg(feature = "test-sanatate")]
fn test_health() {
    use shell::sanatate::{self, Level};
    assert_eq!(sanatate::signature(b"cheie-de-test-panou-cyber-universe-0123456789", "{}"), "ebcc1d377cf324d4bdde7cea273ff5c46dbaf991d311940c11da2d17b0a3e91f");
    assert!(sanatate::space_level(100, 4) == Level::Bad && sanatate::space_level(100, 10) == Level::Warn && sanatate::space_level(100, 50) == Level::Good);
    let put = |p: &str, d: &[u8]| {
        let _ = fs::remove(p);
        fs::create(p, fs::Kind::File).expect("test sanatate: fisier");
        assert!(fs::write(p, 0, d) == Ok(d.len()));
    };
    let _ = fs::create("/disk/raport", fs::Kind::Dir);
    put("/disk/raport/cadere-hello.txt", b"== Cyber Universe: un program a cazut ==\nprogram: hello\ncauza: test\ncand: 2026-12-05 10:00 (la 5 s de la pornire)\n");
    let deadline = arch::x86_64::apic::ticks() + 20 * arch::x86_64::apic::HZ;
    while !net::ready() {
        assert!(arch::x86_64::apic::ticks() < deadline, "test sanatate: DHCP nu a dat adresa");
        sched::sleep_ms(100);
    }
    let c = sanatate::checks();
    let names: alloc::vec::Vec<&str> = c.iter().map(|x| x.name).collect();
    assert!(names == ["disc", "stick", "memorie", "retea", "ceas", "temperatura", "caderi", "jurnal", "servicii"], "test sanatate: {:?}", names);
    let level = |n: &str| c.iter().find(|x| x.name == n).map(|x| x.level).unwrap();
    let detail = |n: &str| c.iter().find(|x| x.name == n).map(|x| x.detail.clone()).unwrap();
    assert!(level("disc") == Level::Good && detail("disc").contains("scriere permisa"), "test sanatate: disc {}", detail("disc"));
    assert!(level("stick") == Level::Warn && level("retea") == Level::Good && level("memorie") == Level::Good && level("ceas") == Level::Good);
    assert!(level("caderi") == Level::Warn && detail("caderi").contains("hello (/disk, 2026-12-05 10:00)"), "test sanatate: caderi {}", detail("caderi"));
    serial_println!("{}", sanatate::text(&c).trim_end());
    serial_println!("test: sanatate: 9 verificari (disc, stick lipsa, retea, caderi din raport) OK");
    sanatate::at_boot();
    let local = alloc::string::String::from_utf8(fs::read_all(sanatate::LOCAL).unwrap_or_default()).unwrap_or_default();
    assert!(local.starts_with("sanatate: 9 verificari") && local.contains("caderi"), "test sanatate: {}", local);
    let _ = fs::create("/etc/hub", fs::Kind::Dir);
    put("/etc/hub/panou.cheie", b"cheie-de-test-panou-cyber-universe-0123456789");
    put("/etc/hub/panou.conf", b"# test\nadresa = 10.0.2.2:18464\n");
    let r = sanatate::command(&["trimite"]);
    assert!(r.contains("trimis panoului: 200"), "test sanatate: {}", r);
    serial_println!("{}", r.trim_end());
    let (_, ip, port) = shell::panou::target().expect("test sanatate: tinta");
    let r = sanatate::send(b"alta-cheie-de-test-care-nu-e-a-panoului-0123", ip, port).expect("test sanatate: a doua trimitere");
    assert!(r.starts_with("403"), "test sanatate: cheia gresita: {}", r);
    assert!(shell::auto::allowed("sanatate").is_ok() && shell::auto::allowed("sanatate trimite").is_err());
    serial_println!("test: sanatate OK (panoul a primit raportul; cheia gresita refuzata)");
}

#[cfg(all(feature = "test-copii", not(feature = "test-copii-tuf")))]
fn test_copies() {
    use alloc::{format, string::String, vec::Vec};
    use shell::copii;
    let put = |path: &str, data: &[u8]| {
        let _ = fs::remove(path);
        fs::create(path, fs::Kind::File).expect("test copii: fisier");
        assert!(fs::write(path, 0, data) == Ok(data.len()), "test copii: scriere {}", path);
    };
    let mkdir = |p: &str| {
        let _ = fs::create(p, fs::Kind::Dir);
    };
    let read = |p: &str| fs::read_all(p).unwrap_or_default();

    // 1. The rules, without files.
    for bad in ["documente/firmware/nvidia.bin", "firmware/x", "config/claude.cheie", "config/claude.cheie.vechi", "documente/github.token",
        "cyber.rw", "hub/sinc.cheie", "documente/X.CHEIE", "copii/copie-1.cc", ".cos/a",
        // P6-360: every secret the kernel hides (claude.key too) and the whole hub folder (keys, switches, journals).
        "config/claude.key", "documente/CLAUDE.KEY", "hub/panou-jurnal.txt", "hub/agent-placa.txt", "hub/la-pornire", "hub"] {
        assert!(copii::excluded(bad), "test copii: `{}` trebuia exclus", bad);
    }
    for good in ["documente/a.txt", "config/settings.toml", "documente/firmware-notite.txt", "sincron/cheie.txt"] {
        assert!(!copii::excluded(good), "test copii: `{}` exclus degeaba", good);
    }
    let c = crate::proc::rights::canonical("/etc/hub/copii.cheie").expect("test: cale");
    assert!(crate::proc::rights::is_kernel_only(&c), "test copii: copii.cheie trebuie sa fie doar a nucleului");
    for bad in ["", "/a", "a/../b", "..", "a//b", "a/./b", "a\nb"] {
        assert!(!copii::safe_rel(bad), "test copii: cale `{:?}` acceptata", bad);
    }
    let c = copii::parse_conf("dosare = \"documente, /config/, ../x\"\nseif = \"nu\"\npastreaza = 3\n");
    assert!(c.dirs == ["documente", "config"] && !c.vault && c.keep == 3 && c.weeks == 4, "test copii: setarile: {:?}", c);
    assert_eq!(copii::days_from_civil(1970, 1, 1), 0);
    assert_eq!(copii::days_from_civil(2026, 12, 5), 20792);
    let today = copii::days_from_civil(2026, 12, 5); // a Saturday
    let n = |s: &str| String::from(s);
    // The newest 7 stay; this week already has copies kept, so its older ones (30 Nov) leave; of the 4 weeks before,
    // the newest of each stays (25 Nov, 12 Nov, 6 Nov; none on 16-22 Nov); older than 4 weeks (20 Oct) leaves.
    let names: Vec<String> = ["copie-20261020-100000.cc", "copie-20261105-100000.cc", "copie-20261106-100000.cc", "copie-20261112-100000.cc",
        "copie-20261125-100000.cc", "copie-20261130-090000.cc", "copie-20261130-100000.cc", "copie-20261201-100000.cc", "copie-20261202-100000.cc",
        "copie-20261203-100000.cc", "copie-20261203-110000.cc", "copie-20261204-100000.cc", "copie-20261205-100000.cc", "copie-20261205-110000.cc"]
        .iter().map(|s| n(s)).collect();
    let gone = copii::to_drop(&names, 7, 4, today);
    assert!(gone == [n("copie-20261020-100000.cc"), n("copie-20261105-100000.cc"), n("copie-20261130-090000.cc"), n("copie-20261130-100000.cc")],
        "test copii: rotatia: {:?}", gone);
    // Copies made in the same second: the plain one is the oldest, then -2, -3, ..., -10 (not the name order).
    let mut same = [n("copie-20261205-100001.cc"), n("copie-20261205-100000-10.cc"), n("copie-20261205-100000-2.cc"), n("copie-20261205-100000.cc")];
    same.sort_by(|a, b| copii::age_key(a).cmp(&copii::age_key(b)));
    assert!(same == [n("copie-20261205-100000.cc"), n("copie-20261205-100000-2.cc"), n("copie-20261205-100000-10.cc"), n("copie-20261205-100001.cc")],
        "test copii: ordinea in aceeasi secunda: {:?}", same);
    assert!(copii::fits(1, copii::RESERVE + 1) && !copii::fits(2, copii::RESERVE + 1));
    // Step 2, the schedule: none yet = due; the newest one counts; a missed one is due at once.
    let t = copii::time_of("copie-20261205-100000.cc").expect("test copii: ora din nume");
    assert_eq!(t, 20792 * 86400 + 10 * 3600);
    assert!(copii::time_of("copie-20261205-100000-2.cc") == Some(t) && copii::time_of("altceva.cc").is_none());
    assert!(copii::due(&[], t, 24) && !copii::due(&names, t + 3600, 24) && copii::due(&names, t + 24 * 3600 + 3600, 24));
    assert!(copii::parse_conf("ore = 6").hours == 6 && copii::parse_conf("ore = 0").hours == 1 && copii::parse_conf("").hours == 24);
    // ustar: a long name with diacritics goes in and comes out the same, piece by piece.
    let long = format!("documente/{}/fisier ăîșțâ.txt", "d".repeat(120));
    let mut arch = Vec::new();
    arch.extend_from_slice(&fs::tar::header(&long, 3, 0).expect("test copii: antet"));
    arch.extend_from_slice(b"abc");
    arch.extend_from_slice(&[0u8; 509]);
    arch.extend_from_slice(&fs::tar::END);
    let mut seen = Vec::new();
    let mut scan = fs::tar::Scan::default();
    for piece in arch.chunks(7) {
        scan.feed(piece, &mut |it| {
            match it {
                fs::tar::Item::File { name, size } => seen.push(format!("{} {}", name, size)),
                fs::tar::Item::Data(d) => seen.push(String::from_utf8_lossy(d).into_owned()),
                fs::tar::Item::FileEnd => seen.push(String::from("/")),
                fs::tar::Item::End => seen.push(String::from("end")),
            }
            Ok(())
        }).expect("test copii: scan");
    }
    assert!(scan.ended() && seen.first() == Some(&format!("{} 3", long)) && seen.concat().contains("abc") && seen.last().map(|s| s.as_str()) == Some("end"), "test copii: scan: {:?}", seen);
    serial_println!("test: copii: lista neagra, cai, setari, rotatia, programarea, ustar pe bucati OK");

    // 2. The files of the test "stick".
    for d in ["/disk/documente", "/disk/documente/firmware", "/disk/documente/adanc", "/disk/documente/adanc/mai adanc", "/disk/config", "/disk/sincron", "/disk/hub", "/disk/agenda"] {
        mkdir(d);
    }
    put("/disk/documente/a.txt", b"varianta buna");
    put("/disk/documente/nume cu spatii ăîș.txt", "diacritice: ăîșțâ".as_bytes());
    let big: Vec<u8> = (0..1024 * 1024u32).map(|i| (i.wrapping_mul(2654435761) >> 13) as u8).collect();
    put("/disk/documente/mare.bin", &big);
    put("/disk/documente/gol.txt", b"");
    put("/disk/documente/adanc/mai adanc/jos.txt", b"jos de tot");
    put("/disk/documente/firmware/nvidia.bin", b"NU SE COPIAZA");
    put("/disk/documente/claude.cheie", b"NU SE COPIAZA");
    put("/disk/documente/github.token", b"NU SE COPIAZA");
    put("/disk/config/copii.toml", b"# test\npastreaza = 7\n");
    put("/disk/sincron/s.txt", b"din sincron");
    put("/disk/agenda/agenda.cus", b"CYBAGND1 agenda criptata de proba"); // P6-TUF-60: the agenda is copied too
    put("/disk/seif.cus", b"CYBSEIF1 seif de proba");
    let _ = fs::remove("/disk/hub/copii.cheie");
    let r = copii::command(&["acum"]);
    assert!(r.contains("lipseste cheia"), "test copii: fara cheie: {}", r);
    put("/disk/hub/copii.cheie", b"cheie-de-test-copii-cyber-universe-0123456789");
    assert!(copii::command(&["cheie"]).contains("exista deja"), "test copii: cheia s-ar fi schimbat");

    // 3. A copy, checked.
    let line = copii::make().expect("test copii: copia");
    serial_println!("{}", line);
    assert!(line.contains("9 fisiere") && line.contains("verificata") && line.contains("sarite (lista neagra): 3"), "test copii: {}", line);
    let first = copii::names().pop().expect("test copii: nicio copie");
    let path = format!("/disk/copii/{}", first);
    let v = copii::command(&["verifica", &first]);
    assert!(v.contains("e buna: 9 fisiere"), "test copii: verifica: {}", v);
    serial_println!("COPII: prima {}", first);

    // 4. Damaged, cut, wrong key: refused.
    let good = read(&path);
    let key = read("/disk/hub/copii.cheie");
    let mut bad = good.clone();
    bad[good.len() / 2] ^= 0x40;
    put("/disk/stricata.cc", &bad);
    let e = copii::check("/disk/stricata.cc", &key).expect_err("test copii: octetul stricat nu e prins");
    assert!(e.contains("nu se verifica"), "test copii: stricata: {}", e);
    put("/disk/taiata.cc", &good[..good.len() - copii::PIECE / 2]);
    assert!(copii::check("/disk/taiata.cc", &key).is_err(), "test copii: copia taiata trece");
    assert!(copii::check(&path, b"alta-cheie-alta-cheie-alta-cheie-00").is_err(), "test copii: cheia gresita trece");
    // Made by hand: no GATA.txt; a path with `..` in it.
    let toc = |files: &[(&str, &[u8])]| {
        let mut body = String::from("# cyber-copii-1 cuprins\n# copie: test\n");
        for (p, d) in files {
            body.push_str(&format!("{} {} {}\n", cyber_crypto::sha2::Sha256::digest(d).iter().map(|b| format!("{:02x}", b)).collect::<String>(), d.len(), p));
        }
        let sum: String = cyber_crypto::sha2::Sha256::digest(body.as_bytes()).iter().map(|b| format!("{:02x}", b)).collect();
        body.push_str(&format!("# suma: {}\n", sum));
        body
    };
    let craft = |out: &str, files: &[(&str, &[u8])], end: bool| {
        let mut s = copii::Sealer::new(out, &key).expect("test copii: sealer");
        let mut one = |s: &mut copii::Sealer, n: &str, d: &[u8]| {
            s.push(&fs::tar::header(n, d.len() as u64, 0).unwrap()).unwrap();
            s.push(d).unwrap();
            s.push(&[0u8; 512][..fs::tar::padding(d.len() as u64)]).unwrap();
        };
        let t = toc(files);
        one(&mut s, "CUPRINS.txt", t.as_bytes());
        for (p, d) in files {
            one(&mut s, p, d);
        }
        if end {
            one(&mut s, "GATA.txt", b"gata");
        }
        s.push(&fs::tar::END).unwrap();
        s.finish().unwrap();
    };
    craft("/disk/copii/copie-fara-gata.cc.x", &[("documente/a.txt", b"x")], false);
    let e = copii::check("/disk/copii/copie-fara-gata.cc.x", &key).expect_err("test copii: fara GATA trece");
    assert!(e.contains("GATA"), "test copii: fara GATA: {}", e);
    craft("/disk/copii/copie-urata.cc.x", &[("documente/../../etc/x", b"rau")], true);
    let e = copii::restore("/disk/copii/copie-urata.cc.x", None).expect_err("test copii: `..` pus la loc");
    assert!(e.contains("cale refuzata"), "test copii: `..`: {}", e);
    assert!(fs::kind("/etc/x").is_err());
    for p in ["/disk/stricata.cc", "/disk/taiata.cc", "/disk/copii/copie-fara-gata.cc.x", "/disk/copii/copie-urata.cc.x"] {
        let _ = fs::remove(p);
    }
    serial_println!("test: copii: octet stricat, copie taiata, cheie gresita, fara GATA.txt, cale cu .. refuzate OK");

    // 5. Put back: one file, then all.
    put("/disk/documente/a.txt", b"varianta stricata");
    let _ = fs::remove("/disk/documente/adanc/mai adanc/jos.txt");
    let r = copii::command(&["pune-la-loc", &first, "documente/a.txt"]);
    assert!(r.contains("1 fisiere puse la loc") && r.contains("1 vechi"), "test copii: un fisier: {}", r);
    assert!(read("/disk/documente/a.txt") == b"varianta buna", "test copii: a.txt nu e cel bun");
    assert!(fs::kind("/disk/documente/adanc/mai adanc/jos.txt").is_err(), "test copii: a pus la loc mai mult decat un fisier");
    let trash: Vec<String> = fs::list("/disk/.cos/copii").unwrap_or_default().into_iter().map(|(n, _)| n).collect();
    assert!(trash.iter().any(|t| read(&format!("/disk/.cos/copii/{}/documente/a.txt", t)) == b"varianta stricata"), "test copii: varianta veche nu e in cos: {:?}", trash);
    let r = copii::command(&["pune-la-loc", &first]);
    assert!(r.contains("9 fisiere puse la loc") && read("/disk/agenda/agenda.cus").starts_with(b"CYBAGND1"), "test copii: toate: {}", r);
    assert!(read("/disk/documente/adanc/mai adanc/jos.txt") == b"jos de tot" && read("/disk/documente/mare.bin") == big, "test copii: fisierele puse la loc");
    assert!(read("/disk/documente/firmware/nvidia.bin") == b"NU SE COPIAZA");
    assert!(copii::command(&["pune-la-loc", &first, "documente/nu-exista.txt"]).contains("nu e in copie"));
    serial_println!("test: copii: un fisier pus la loc (cel vechi in cos), apoi toate OK");

    // 6. Rotation: 8 copies today -> 7 kept.
    for _ in 0..7 {
        copii::make().expect("test copii: copie in plus");
    }
    let left = copii::names();
    assert!(left.len() == 7 && !left.contains(&first), "test copii: dupa 8 copii raman {:?}", left);
    serial_println!("test: copii: 8 copii -> 7, cea mai veche in cos OK");
    serial_println!("COPII: ultima {}", left.last().unwrap());
    // Step 4: the window lists them (screenshot), Esc closes it.
    let app = proc::spawn_path("/bin/copii", &["copii"]).expect("test copii: /bin/copii");
    let deadline = arch::x86_64::apic::ticks() + 20 * arch::x86_64::apic::HZ;
    while !ui::top_window().is_some_and(|(o, _)| o == app) {
        assert!(arch::x86_64::apic::ticks() < deadline, "test copii: fereastra nu se deschide");
        sched::sleep_ms(20);
    }
    sched::sleep_ms(500);
    serial_println!("COPII: captura");
    sched::sleep_ms(1500);
    drivers::keyboard::push_key(drivers::keyboard::Key::Escape);
    assert!(proc::wait(app) == 0, "test copii: fereastra nu iese cu 0");
    serial_println!("test: copii: fereastra cu lista OK");

    // 7. A full disk: the copy does not start, nothing is left behind.
    let (_, free) = fs::space("/disk").ok().flatten().expect("test copii: spatiul");
    let fill = free.saturating_sub(copii::RESERVE + 512 * 1024);
    let _ = fs::create("/disk/umplutura.bin", fs::Kind::File);
    let chunk = alloc::vec![0x55u8; 1024 * 1024];
    let mut at = 0u64;
    while at < fill {
        let n = (fill - at).min(chunk.len() as u64) as usize;
        if fs::write("/disk/umplutura.bin", at, &chunk[..n]) != Ok(n) {
            break;
        }
        at += n as u64;
    }
    let before = copii::names();
    let e = copii::make().expect_err("test copii: copia a pornit pe discul plin");
    assert!(e.contains("nu e loc"), "test copii: disc plin: {}", e);
    assert!(copii::names() == before && !fs::list("/disk/copii").unwrap_or_default().iter().any(|(n, _)| n.ends_with(".nou")), "test copii: a ramas ceva");
    fs::remove("/disk/umplutura.bin").expect("test copii: umplutura");
    let _ = fs::flush("/disk");
    serial_println!("test: copii: disc plin: copia nu porneste OK");
    serial_println!("test: copii OK");
}

#[cfg(feature = "test-servicii")]
fn test_services() {
    use drivers::keyboard::{Key, push_key};
    use input::{MouseEvent, push_mouse};
    let file = "/disk/config/settings.toml";
    let read = || alloc::string::String::from_utf8_lossy(&fs::read_all(file).unwrap_or_default()).into_owned();
    let _ = fs::create("/disk/config", fs::Kind::Dir);
    let _ = fs::remove(file);
    fs::create(file, fs::Kind::File).expect("test: setari");
    fs::write(file, 0, b"tastatura = \"ro\"\n").expect("test: setari");
    assert!(servicii::enabled("hub") && servicii::enabled("desktop") && servicii::enabled("nu-exista"), "test servicii: implicit pornite");
    let list = servicii::command(&[]);
    assert!(list.contains("desktop") && list.contains("pornit") && list.contains("mereu"), "test servicii: lista: {}", list);
    let r = servicii::command(&["opreste", "hub"]);
    assert!(r.contains("hub: oprit"), "test servicii: opreste: {}", r);
    assert!(!servicii::enabled("hub") && servicii::enabled("desktop"), "test servicii: hub nu e oprit");
    assert!(read().contains("tastatura = \"ro\"") && read().contains("pornire_hub = \"oprit\""), "test servicii: fisierul: {}", read());
    assert!(servicii::command(&["opreste", "revenire"]).contains("siguranta"), "test servicii: revenirea s-a oprit");
    assert!(servicii::command(&["opreste", "nimic"]).contains("nu exista"), "test servicii: un nume necunoscut");
    servicii::command(&["porneste", "hub"]);
    assert!(servicii::enabled("hub") && read().matches("pornire_hub").count() == 1, "test servicii: porneste: {}", read());
    assert!(fs::kind("/disk/config/settings.toml.nou").is_err(), "test servicii: a ramas settings.toml.nou");
    // A stop between "remove the old file" and "rename the new one" leaves only `.nou`: it is put back, not lost.
    let whole = read();
    fs::rename(file, "/disk/config/settings.toml.nou").expect("test: redenumire");
    let _ = servicii::enabled("hub"); // the first read of the settings, as at start-up
    assert!(fs::kind(file) == Ok(fs::Kind::File) && read() == whole, "test servicii: setarile nu au fost puse la loc: {}", read());
    assert!(fs::kind("/disk/config/settings.toml.nou").is_err(), "test servicii: .nou a ramas dupa punerea la loc");
    serial_println!("test: servicii din shell OK");

    let wait_for = |what: &str, ok: &dyn Fn() -> bool| {
        let deadline = arch::x86_64::apic::ticks() + 20 * arch::x86_64::apic::HZ;
        while !ok() {
            assert!(arch::x86_64::apic::ticks() < deadline, "test servicii: {}", what);
            sched::sleep_ms(20);
        }
    };
    let click = |x: usize, y: usize| {
        let (cx, cy) = ui::cursor().expect("test: serverul grafic nu merge");
        push_mouse(MouseEvent { dx: (x as isize - cx as isize) as i16, dy: (y as isize - cy as isize) as i16, buttons: 0 });
        push_mouse(MouseEvent { dx: 0, dy: 0, buttons: 1 });
        push_mouse(MouseEvent { dx: 0, dy: 0, buttons: 0 });
        sched::sleep_ms(300);
    };
    let app = proc::spawn_path("/bin/settings", &["settings", "pornire"]).expect("test: settings");
    wait_for("Setari nu porneste", &|| ui::top_window().is_some_and(|(o, _)| o == app));
    sched::sleep_ms(500);
    let (_, (sx, sy)) = ui::top_window().unwrap();
    // The 5th line (seif): its button at (W - 16 - 110 .. W - 16, ROW_Y + 4 * LINE_H ..) of the 720 x 440 window.
    let (bx, by) = (sx + 720 - 16 - 110 + 50, sy + 52 + 28 + 4 * 20 + 9);
    click(bx, by);
    assert!(servicii::enabled("seif"), "test servicii: prima apasare a schimbat deja");
    serial_println!("SERVICII: captura");
    sched::sleep_ms(1500);
    click(bx, by);
    wait_for("a doua apasare nu a oprit seiful", &|| !servicii::enabled("seif"));
    assert!(read().contains("tastatura = \"ro\""), "test servicii: Setari a pierdut alte randuri: {}", read());
    push_key(Key::Escape);
    assert!(proc::wait(app) == 0, "test servicii: Setari nu iese cu 0");
    serial_println!("test: servicii din Setari > Pornire OK");
    serial_println!("test: servicii OK");
}

/// P6-TUF-42 (coada #40): stress for the new tools on the FAT32 test disk. Odd names (spaces, diacritics, 200
/// characters, a dot first, a deep folder); an 8 MiB file written and read back in pieces; a settings file bigger than
/// the apps' buffer (the kernel keeps every line, Setari refuses to save instead of cutting it); a full disk (the
/// settings keep their old text, the vault refuses a new entry and stays whole, everything works again once freed).
#[cfg(feature = "test-stres")]
fn test_stress() {
    use alloc::{format, string::String, vec::Vec};
    use cyber_crypto::{sha2::Sha256, Digest};
    let root = "/disk/stres";
    let _ = fs::create(root, fs::Kind::Dir);
    let put = |path: &str, data: &[u8]| -> Result<usize, fs::FsError> {
        let _ = fs::remove(path);
        fs::create(path, fs::Kind::File)?;
        fs::write(path, 0, data)
    };

    // 1. Names.
    let long = format!("{}.txt", "n".repeat(200));
    let names: [&str; 9] = ["nume cu spatii.txt", "diacritice-ăîșțâ ĂÎȘȚÂ.txt", &long, ".incepe-cu-punct", "MAJUSCULE.TXT",
        "a.b.c.d.txt", "fara-extensie", "emoji-🙂.txt", "  spatii la capete  .txt"];
    for n in names {
        let path = format!("{}/{}", root, n);
        assert!(put(&path, n.as_bytes()).is_ok_and(|w| w == n.len()), "test stres: nu pot scrie `{}`", n);
        assert!(fs::read_all(&path).ok().as_deref() == Some(n.as_bytes()), "test stres: `{}` citit altfel", n);
    }
    let listed: Vec<String> = fs::list(root).expect("test stres: lista").into_iter().map(|(n, _)| n).collect();
    for n in names {
        assert!(listed.iter().any(|l| l == n), "test stres: `{}` lipseste din lista: {:?}", n, listed);
    }
    // Two names that differ only in case are the same file on FAT32: the second create says it exists.
    assert!(fs::create(&format!("{}/majuscule.txt", root), fs::Kind::File).is_err(), "test stres: majuscule.txt ar fi un al doilea fisier");
    let mut deep = String::from(root);
    for i in 0..12 {
        deep.push_str(&format!("/nivel {}", i));
        fs::create(&deep, fs::Kind::Dir).expect("test stres: dosar adanc");
    }
    let deep_file = format!("{}/adanc.txt", deep);
    put(&deep_file, b"jos de tot").expect("test stres: fisier adanc");
    assert!(fs::read_all(&deep_file).ok().as_deref() == Some(&b"jos de tot"[..]), "test stres: fisierul adanc");
    fs::rename(&format!("{}/{}", root, long), &format!("{}/redenumit lung ș.txt", root)).expect("test stres: redenumire");
    assert!(fs::read_all(&format!("{}/redenumit lung ș.txt", root)).is_ok_and(|d| d == long.as_bytes()), "test stres: dupa redenumire");
    serial_println!("test: stres nume ciudate OK ({} nume, 12 dosare adanci, redenumire)", names.len());

    // 2. A big file in pieces.
    let big = format!("{}/mare.bin", root);
    let _ = fs::remove(&big);
    fs::create(&big, fs::Kind::File).expect("test stres: mare");
    let piece: Vec<u8> = (0..64 * 1024u32).map(|i| (i.wrapping_mul(2654435761) >> 24) as u8).collect();
    let mut h = Sha256::new();
    for i in 0..128u64 {
        let mut p = piece.clone();
        p[0] = i as u8;
        assert!(fs::write(&big, i * p.len() as u64, &p).is_ok_and(|n| n == p.len()), "test stres: scriere mare la {}", i);
        h.update(&p);
    }
    let want = h.finish();
    let mut h = Sha256::new();
    let mut buf = alloc::vec![0u8; 100_000];
    let mut at = 0u64;
    loop {
        let n = fs::read(&big, at, &mut buf).expect("test stres: citire mare");
        if n == 0 {
            break;
        }
        h.update(&buf[..n]);
        at += n as u64;
    }
    assert!(at == 8 << 20 && h.finish() == want, "test stres: fisierul de 8 MiB citit altfel ({} octeti)", at);
    fs::remove(&big).expect("test stres: stergere mare");
    serial_println!("test: stres fisier de 8 MiB OK");

    // 3. A settings file bigger than the apps' 2 KiB buffer.
    let file = "/disk/config/settings.toml";
    let _ = fs::create("/disk/config", fs::Kind::Dir);
    let mut text = String::from("tastatura = \"ro\"\n");
    for i in 0..60 {
        text.push_str(&format!("# rand de umplutura {:02} pentru testul de stres al setarilor ..........\n", i));
    }
    text.push_str("nume = \"Ultimul Rand\"\n");
    assert!(text.len() > 3000);
    put(file, text.as_bytes()).expect("test stres: setari mari");
    servicii::set("hub", false).expect("test stres: servicii pe setari mari");
    let after = String::from_utf8_lossy(&fs::read_all(file).unwrap_or_default()).into_owned();
    assert!(after.contains("Ultimul Rand") && after.contains("umplutura 59") && after.contains("pornire_hub = \"oprit\""), "test stres: nucleul a pierdut randuri");
    // Setari (2 KiB buffer) must refuse to save rather than cut the file.
    use drivers::keyboard::{Key, push_key};
    use input::{MouseEvent, push_mouse};
    let wait_for = |what: &str, ok: &dyn Fn() -> bool| {
        let deadline = arch::x86_64::apic::ticks() + 20 * arch::x86_64::apic::HZ;
        while !ok() {
            assert!(arch::x86_64::apic::ticks() < deadline, "test stres: {}", what);
            sched::sleep_ms(20);
        }
    };
    let click = |x: usize, y: usize| {
        let (cx, cy) = ui::cursor().expect("test: serverul grafic nu merge");
        push_mouse(MouseEvent { dx: (x as isize - cx as isize) as i16, dy: (y as isize - cy as isize) as i16, buttons: 0 });
        push_mouse(MouseEvent { dx: 0, dy: 0, buttons: 1 });
        push_mouse(MouseEvent { dx: 0, dy: 0, buttons: 0 });
        sched::sleep_ms(400);
    };
    let app = proc::spawn_path("/bin/settings", &["settings"]).expect("test: settings");
    wait_for("Setari nu porneste", &|| ui::top_window().is_some_and(|(o, _)| o == app));
    sched::sleep_ms(500);
    let (_, (sx, sy)) = ui::top_window().unwrap();
    click(sx + 720 - 150 + 60, sy + 440 - 46 + 15); // Salveaza
    sched::sleep_ms(500);
    let now = String::from_utf8_lossy(&fs::read_all(file).unwrap_or_default()).into_owned();
    assert!(now == after, "test stres: Setari a taiat fisierul de setari ({} -> {} octeti)", after.len(), now.len());
    push_key(Key::Escape);
    assert!(proc::wait(app) == 0, "test stres: Setari nu iese cu 0");
    serial_println!("test: stres setari mari OK (nucleul pastreaza tot, Setari refuza sa taie)");

    // 4. A full disk.
    put(file, b"tastatura = \"ro\"\n").expect("test stres: setari mici");
    let _ = fs::remove("/disk/seif.cus");
    seif::create("/disk/seif.cus", b"parola-de-test", cyber_crypto::argon2::Params { m: 64, t: 1, p: 1 }).expect("test stres: seif");
    seif::put("a", b"1").expect("test stres: seif a");
    let filler = format!("{}/umplutura.bin", root);
    let _ = fs::remove(&filler);
    fs::create(&filler, fs::Kind::File).expect("test stres: umplutura");
    let block = alloc::vec![0x5Au8; 1 << 20];
    let mut at = 0u64;
    loop {
        match fs::write(&filler, at, &block) {
            Ok(n) if n == block.len() => at += n as u64,
            Ok(n) => {
                at += n as u64;
                break;
            }
            Err(_) => break,
        }
    }
    // The last clusters too (a smaller write may still fit; a cluster is at least 512 bytes).
    for size in [65536usize, 4096, 512] {
        while fs::write(&filler, at, &block[..size]).is_ok_and(|n| n == size) {
            at += size as u64;
        }
    }
    serial_println!("test: stres disc plin dupa {} MiB", at >> 20);
    let before = fs::read_all(file).expect("test stres: setari");
    let r = servicii::set("consola", false);
    assert!(r.is_err(), "test stres: pe disc plin servicii a zis {:?}", r);
    assert!(fs::read_all(file).ok().as_deref() == Some(&before[..]), "test stres: disc plin: setarile s-au stricat");
    assert!(fs::create(&format!("{}/inca-unul.txt", root), fs::Kind::File).is_err() || fs::write(&format!("{}/inca-unul.txt", root), 0, &block[..65536]).map_or(true, |n| n < 65536), "test stres: discul nu e plin");
    let _ = fs::remove(&format!("{}/inca-unul.txt", root));
    let secret = alloc::vec![7u8; 200 * 1024];
    let v = seif::put("mare", &secret);
    assert!(v.is_err(), "test stres: seiful a primit o intrare pe disc plin");
    assert!(seif::names().ok() == Some(alloc::vec![String::from("a")]), "test stres: seiful a pastrat in memorie intrarea nesalvata");
    assert!(fs::kind("/disk/seif.cus.nou").is_err(), "test stres: a ramas seif.cus.nou");
    seif::close();
    assert!(seif::open(b"parola-de-test") == Ok(1), "test stres: seiful nu se mai deschide dupa discul plin");
    serial_println!("test: stres disc plin: setarile raman intregi, servicii refuza ({}), seiful ramane intreg", r.unwrap_err());
    fs::remove(&filler).expect("test stres: stergere umplutura");
    seif::put("mare", &secret).expect("test stres: seiful dupa eliberare");
    seif::close();
    fs::remove("/disk/seif.cus").expect("test stres: stergere seif");
    servicii::set("consola", false).expect("test stres: dupa eliberare");
    assert!(!servicii::enabled("consola"), "test stres: dupa eliberare consola nu e oprita");
    for n in names.iter().filter(|n| **n != long.as_str()) {
        fs::remove(&format!("{}/{}", root, n)).expect("test stres: curatenie");
    }
    serial_println!("test: stres OK");
}

#[cfg(feature = "test-drepturi")]
fn test_app_rights() {
    let put = |p: &str, data: &[u8]| {
        let _ = fs::remove(p);
        fs::create(p, fs::Kind::File).expect("test: fisier nou");
        fs::write(p, 0, data).expect("test: scriere");
    };
    for d in ["/disk/documente", "/disk/config", "/disk/modules", "/disk/modules/vechi"] {
        let _ = fs::create(d, fs::Kind::Dir);
    }
    put("/disk/documente/a.txt", b"un document");
    put("/disk/config/x.txt", b"o setare");
    put("/disk/github.token", b"valoare de proba, nu e un token");
    // A module from before P6-TUF-27 (no marker yet).
    put("/disk/modules/vechi/module.toml", b"name = \"vechi\"\nversion = \"1.0\"\n");
    put("/disk/modules/index", b"vechi\n");
    let _ = modmgr::rights_of("vechi");
    assert!(modmgr::approved("vechi") == alloc::vec![alloc::string::String::from("toate")], "test drepturi: modulul vechi nu a primit drepturile de dinainte");
    let run = |what: &str| {
        serial_println!("test: drepturi: {}", what);
        let id = modmgr::start("drepturi").expect("test drepturi: pornire");
        let code = proc::wait(id);
        assert!(code == 0, "test drepturi: programul modulului a iesit cu {}", code);
    };
    modmgr::install("/disk/pachete/drepturi.cum").expect("test drepturi: instalare");
    assert!(modmgr::approved("drepturi").is_empty(), "test drepturi: instalarea a aprobat singura");
    run("neaprobat");
    assert!(fs::read_all("/disk/modules/drepturi/date/note.txt").is_ok(), "test drepturi: modulul nu si-a scris datele");
    modmgr::approve("drepturi").expect("test drepturi: aprobare");
    run("aprobat");
    assert!(fs::kind("/disk/documente/b.txt").is_err(), "test drepturi: modulul a scris in documente");
    modmgr::upgrade("/disk/pachete/drepturi-2.cum").expect("test drepturi: actualizare");
    run("versiunea 2, inainte de aprobare");
    modmgr::approve("drepturi").expect("test drepturi: aprobare 2");
    run("versiunea 2 aprobata");
    // P6-TUF-73 (coada #72): the version before the update was kept; back to it and forward again, the data moving along.
    let version = || modmgr::installed().unwrap().into_iter().find(|m| m.name == "drepturi").map(|m| m.version).unwrap_or_default();
    let (v2, v1) = (version(), modmgr::previous("drepturi").expect("test inapoi: versiunea dinainte nu s-a pastrat").version);
    assert!(v1 != v2, "test inapoi: aceeasi versiune {}", v1);
    let (back, kept) = modmgr::rollback("drepturi").expect("test inapoi: inapoi");
    assert!(back.version == v1 && kept.version == v2 && version() == v1, "test inapoi: acum {} (asteptat {})", version(), v1);
    assert!(modmgr::previous("drepturi").map(|m| m.version) == Some(v2.clone()), "test inapoi: versiunea {} nu s-a pastrat", v2);
    assert!(fs::read_all("/disk/modules/drepturi/date/note.txt").is_ok(), "test inapoi: datele nu au venit cu versiunea veche");
    run("inapoi la versiunea dinainte");
    let id = modmgr::start("drepturi").expect("test inapoi: pornire");
    assert!(modmgr::rollback("drepturi") == Err(modmgr::ModError::Running), "test inapoi: schimbata in timp ce merge");
    proc::wait(id);
    modmgr::rollback("drepturi").expect("test inapoi: din nou inainte");
    assert!(version() == v2 && fs::read_all("/disk/modules/drepturi/date/note.txt").is_ok(), "test inapoi: inainte la {}", v2);
    assert!(modmgr::rollback("nimic") == Err(modmgr::ModError::NotInstalled), "test inapoi: un modul care nu exista");
    serial_println!("test: drepturi: inapoi {} -> {} -> {} OK, datele pastrate", v2, v1, v2);
    modmgr::remove("drepturi").expect("test drepturi: stergere");
    assert!(fs::kind("/disk/modules/drepturi.drepturi").is_err(), "test drepturi: drepturile au ramas dupa stergere");
    assert!(fs::kind("/disk/modules/drepturi.inainte").is_err(), "test inapoi: versiunea dinainte a ramas dupa stergere");

    // Step 2 from the interface: the package opened the way Files opens it (`modules <cale.cum>`) asks first.
    // Esc (Anuleaza): nothing installed. Enter (Permite): installed, with exactly the rights shown approved.
    use drivers::keyboard::{Key, push_key};
    let wait_for = |what: &str, ok: &dyn Fn() -> bool| {
        let deadline = arch::x86_64::apic::ticks() + 20 * arch::x86_64::apic::HZ;
        while !ok() {
            assert!(arch::x86_64::apic::ticks() < deadline, "test drepturi: {}", what);
            sched::sleep_ms(20);
        }
    };
    let open_pkg = || {
        let app = proc::spawn_path("/bin/modules", &["modules", "/disk/pachete/drepturi.cum"]).expect("test: modules");
        wait_for("fereastra Permite / Anuleaza nu porneste", &|| ui::top_window().is_some_and(|(o, _)| o == app));
        sched::sleep_ms(300);
        app
    };
    let app = open_pkg();
    push_key(Key::Escape);
    assert!(proc::wait(app) == 1 && fs::kind("/disk/modules/drepturi").is_err(), "test drepturi: Anuleaza a instalat");
    let app = open_pkg();
    serial_println!("DREPTURI: captura");
    sched::sleep_ms(1500);
    push_key(Key::Enter);
    wait_for("Permite nu a instalat", &|| fs::kind("/disk/modules/drepturi/module.toml").is_ok() && !modmgr::approved("drepturi").is_empty());
    let want = alloc::vec![alloc::string::String::from("retea"), alloc::string::String::from("fisiere:/disk/documente:citire")];
    assert!(modmgr::approved("drepturi") == want, "test drepturi: aprobat din fereastra: {:?}", modmgr::approved("drepturi"));
    sched::sleep_ms(300);
    push_key(Key::Char('q'));
    assert!(proc::wait(app) == 0, "test drepturi: fereastra Module nu iese cu 0");
    serial_println!("test: drepturi din fereastra OK");

    // Steps 5-6: the refusal is noted (the module tries `procese`, which it was not given); the desktop shows it once,
    // a click opens Setari > Aplicatii si drepturi, where Retrage takes `retea` back.
    run("din fereastra");
    assert!(proc::rights::refusals_text().contains("drepturi\tpornirea altor programe"), "test drepturi: refuzul nu e notat: {}", proc::rights::refusals_text());
    use input::{MouseEvent, push_mouse};
    let click = |x: usize, y: usize| {
        let (cx, cy) = ui::cursor().expect("test: serverul grafic nu merge");
        push_mouse(MouseEvent { dx: (x as isize - cx as isize) as i16, dy: (y as isize - cy as isize) as i16, buttons: 0 });
        push_mouse(MouseEvent { dx: 0, dy: 0, buttons: 1 });
        push_mouse(MouseEvent { dx: 0, dy: 0, buttons: 0 });
        sched::sleep_ms(250);
    };
    let _ = modmgr::remove("vechi"); // only `drepturi` in the panel: its rows have fixed places
    let desktop = proc::spawn_path("/bin/desktop", &["desktop"]).expect("test: desktop");
    let (_, h) = ui::screen_size().expect("test: fara ecran");
    sched::sleep_ms(2000);
    click(230, h - 16); // the refusal notice on the bar
    let top_name = || ui::top_window().and_then(|(o, _)| proc::list().into_iter().find(|(id, _)| *id == o).map(|(_, n)| n));
    wait_for("anuntul de refuz nu deschide Setari", &|| top_name().as_deref() == Some("settings"));
    let settings = ui::top_window().map(|(o, _)| o).unwrap_or(0);
    sched::sleep_ms(400);
    serial_println!("DREPTURI-SETARI: captura");
    sched::sleep_ms(1500);
    let (_, (sx, sy)) = ui::top_window().unwrap();
    click(sx + 644, sy + 129); // Retrage on "foloseste internetul"
    wait_for("Retrage nu a retras reteaua", &|| modmgr::approved("drepturi") == alloc::vec![alloc::string::String::from("fisiere:/disk/documente:citire")]);
    push_key(Key::Escape);
    assert!(proc::wait(settings) == 0, "test drepturi: Setari nu iese cu 0");
    proc::kill(desktop);
    proc::wait(desktop);
    modmgr::remove("drepturi").expect("test drepturi: stergere 2");
    serial_println!("test: drepturi refuz, anunt si retragere OK");
    serial_println!("test: drepturi OK");
}

/// The app store (P6-TUF-26, coada #24, step 1): /bin/magazin against the imitation of the catalog host
/// (tools/magazin-test-server.py, 10.0.2.2:18447), with the TEST signing key of the update scenario in
/// /etc/cheie-actualizari.pub. Unsigned or foreign-signed catalogs, a package whose sum or name does not match the signed
/// catalog: refused, nothing installed. A good one: the dependency first, then the app; the download is not left behind.
#[cfg(feature = "test-magazin")]
fn test_magazin() {
    assert!(net::wait_ready(5000), "test: DHCP nu a dat nicio adresa");
    add_test_root();
    let conf = |folder: &str, key: &str| {
        let text = alloc::format!("catalog = https://test.cyber.local:18447/{}/\naddress = 10.0.2.2\ncheie = {}\n", folder, key);
        let _ = fs::remove("/etc/magazin.conf");
        fs::create("/etc/magazin.conf", fs::Kind::File).expect("test: /etc/magazin.conf");
        fs::write("/etc/magazin.conf", 0, text.as_bytes()).expect("test: /etc/magazin.conf");
    };
    let run = |args: &[&str], what: &str| {
        let mut all = alloc::vec!["magazin"];
        all.extend_from_slice(args);
        let id = proc::spawn_path("/bin/magazin", &all).expect("test: /bin/magazin");
        let code = proc::wait_child(id);
        info!("test: magazin ({}) a iesit cu codul {}", what, code);
        code
    };
    let key = "/etc/cheie-actualizari.pub";
    let has = |name: &str| fs::kind(&alloc::format!("/disk/modules/{}/module.toml", name)).is_ok();
    conf("bun", "/etc/nu-exista.pub");
    assert!(run(&["lista"], "fara cheie") == 1, "test: fara cheie magazinul trebuia sa fie inchis");
    conf("nesemnat", key);
    assert!(run(&["lista"], "catalog nesemnat") == 1, "test: un catalog nesemnat trebuia refuzat");
    conf("strain", key);
    assert!(run(&["instaleaza", "salut"], "semnatura straina") == 1, "test: o semnatura straina trebuia refuzata");
    assert!(!has("salut"), "test: salut instalat dintr-un catalog strain");
    conf("bun", key);
    assert!(run(&["lista"], "lista") == 0, "test: lista a esuat");
    assert!(run(&["cauta", "nevoie", "salut"], "cauta") == 0, "test: cautarea a esuat");
    assert!(run(&["instaleaza", "stricat"], "suma gresita") == 1, "test: o suma gresita trebuia refuzata");
    assert!(run(&["instaleaza", "alt-nume"], "alt nume") == 1, "test: un pachet cu alt nume trebuia refuzat");
    assert!(!has("stricat") && !has("alt-nume") && !has("salut"), "test: un pachet refuzat a fost instalat");
    assert!(run(&["instaleaza", "cere-salut"], "cu dependenta") == 0, "test: instalarea a esuat");
    assert!(has("salut") && has("cere-salut"), "test: salut si cere-salut trebuiau instalate");
    assert!(fs::kind("/disk/magazin/salut.cum").is_err() && fs::kind("/disk/magazin/cere-salut.cum").is_err(), "test: descarcarea a ramas pe disc");
    assert!(run(&["instaleaza", "salut"], "deja instalat") == 0, "test: a doua instalare trebuia sa spuna `deja`");
    conf("nou", key);
    assert!(run(&["actualizari"], "actualizari") == 0, "test: actualizari a esuat");
    assert!(run(&["sterge", "cere-salut"], "sterge") == 0 && !has("cere-salut"), "test: stergerea a esuat");
    // Step 2: the window. A screenshot of the first page, then search "cere", Enter (Sigur?), Enter: installed.
    use drivers::keyboard::{Key, push_key};
    let win = proc::spawn_path("/bin/magazin", &["magazin"]).expect("test: /bin/magazin");
    let deadline = arch::x86_64::apic::ticks() + 10 * arch::x86_64::apic::HZ;
    while !ui::top_window().is_some_and(|(o, _)| o == win) {
        assert!(arch::x86_64::apic::ticks() < deadline, "test magazin: fereastra nu porneste");
        sched::sleep_ms(50);
    }
    sched::sleep_ms(2500);
    serial_println!("MAGAZIN: captura");
    sched::sleep_ms(1500);
    for k in ['c', 'e', 'r', 'e'] {
        push_key(Key::Char(k));
        sched::sleep_ms(150);
    }
    push_key(Key::Enter);
    sched::sleep_ms(300);
    assert!(!has("cere-salut"), "test magazin: a instalat fara `Sigur?`");
    push_key(Key::Enter);
    let deadline = arch::x86_64::apic::ticks() + 20 * arch::x86_64::apic::HZ;
    while !has("cere-salut") {
        assert!(arch::x86_64::apic::ticks() < deadline, "test magazin: fereastra nu a instalat cere-salut");
        sched::sleep_ms(100);
    }
    sched::sleep_ms(300);
    push_key(Key::Escape);
    assert!(proc::wait(win) == 0, "test magazin: fereastra nu iese cu 0");
    info!("test: magazin: fereastra a instalat cere-salut dupa `Sigur?`");
    // Step 3: an update in place keeps the app's data (its `date/` folder) and leaves no half-way folder behind.
    let _ = fs::create("/disk/modules/salut/date", fs::Kind::Dir);
    let _ = fs::create("/disk/modules/salut/date/scor.txt", fs::Kind::File);
    fs::write("/disk/modules/salut/date/scor.txt", 0, b"scor 42\n").expect("test: date/scor.txt");
    assert!(run(&["actualizeaza", "tot"], "actualizeaza tot") == 0, "test: actualizarea a esuat");
    let toml = fs::read_all("/disk/modules/salut/module.toml").unwrap_or_default();
    assert!(toml.windows(15).any(|w| w == b"version = \"1.1\""), "test: salut nu e la 1.1");
    assert!(fs::read_all("/disk/modules/salut/date/scor.txt").ok().as_deref() == Some(&b"scor 42\n"[..]), "test: datele lui salut s-au pierdut");
    assert!(fs::read_all("/disk/modules/salut/bin/salut").is_ok(), "test: programul lui salut lipseste dupa actualizare");
    assert!(fs::kind("/disk/modules/salut.nou").is_err() && fs::kind("/disk/modules/salut.vechi").is_err(), "test: a ramas un dosar intermediar");
    assert!(run(&["actualizeaza", "tot"], "a doua oara") == 0, "test: a doua actualizare trebuia sa spuna `la zi`");
    info!("test: magazin: salut 1.0 -> 1.1, date/scor.txt pastrat");
    // P6-TUF-73 (coada #72): `magazin inapoi` puts 1.0 back (1.1 kept), then 1.1 again; the data stays every time.
    let at = |v: &str| {
        let want = alloc::format!("version = \"{}\"", v);
        fs::read_all("/disk/modules/salut/module.toml").unwrap_or_default().windows(want.len()).any(|w| w == want.as_bytes())
    };
    let data = || fs::read_all("/disk/modules/salut/date/scor.txt").ok().as_deref() == Some(&b"scor 42\n"[..]);
    assert!(run(&["inapoi", "salut"], "inapoi") == 0 && at("1.0") && data(), "test: inapoi la 1.0 a esuat");
    assert!(run(&["inapoi", "salut"], "inainte") == 0 && at("1.1") && data(), "test: inapoi la 1.1 a esuat");
    assert!(run(&["inapoi", "cere-salut"], "fara versiune dinainte") == 1, "test: inapoi fara versiune dinainte trebuia refuzat");
    info!("test: magazin: inapoi 1.1 -> 1.0 -> 1.1, date/scor.txt pastrat");
    // Step 6: the kept catalog. An older one (number 7 after 8) is refused; with the address unreachable the kept,
    // re-checked copy is used.
    conf("bun", key);
    assert!(run(&["lista"], "catalog mai vechi") == 1, "test: un catalog mai vechi trebuia refuzat");
    conf("lipsa", key);
    assert!(run(&["lista"], "din copia pastrata") == 0, "test: copia pastrata a catalogului nu a fost folosita");
    // Step 5: a package from a file only when the signed catalog lists exactly its bytes.
    assert!(run(&["sterge", "cere-salut"], "sterge din nou") == 0, "test: stergerea a esuat");
    let mut other = fs::read_all("/disk/pachete/cere-salut.cum").expect("test: /disk/pachete/cere-salut.cum");
    other.extend_from_slice(&[0u8; 512]);
    let _ = fs::create("/disk/strain.cum", fs::Kind::File);
    fs::write("/disk/strain.cum", 0, &other).expect("test: /disk/strain.cum");
    assert!(run(&["fisier", "/disk/strain.cum"], "fisier strain") == 1 && !has("cere-salut"), "test: un pachet din afara catalogului trebuia refuzat");
    assert!(run(&["fisier", "/disk/pachete/cere-salut.cum"], "din fisier") == 0 && has("cere-salut"), "test: instalarea din fisier a esuat");
    info!("test: magazin OK");
}

#[cfg(feature = "test-update")]
fn test_update() {
    assert!(net::wait_ready(5000), "test: DHCP nu a dat nicio adresa");
    add_test_root();
    let conf = b"host = test.cyber.local\nport = 18445\naddress = 10.0.2.2\ntoken = /etc/update-test.token\ndir = /disk\n";
    let _ = fs::create("/etc/update.conf", fs::Kind::File);
    fs::write("/etc/update.conf", 0, conf).expect("test: /etc/update.conf");
    let old_kernel = fs::read_all("/disk/boot/kernel").expect("test: /disk/boot/kernel");
    let run_with = |token: Option<&[u8]>, args: &[&str], what: &str| {
        let _ = fs::remove("/etc/update-test.token");
        if let Some(t) = token {
            fs::create("/etc/update-test.token", fs::Kind::File).expect("test: tokenul");
            fs::write("/etc/update-test.token", 0, t).expect("test: tokenul");
        }
        let start = arch::x86_64::apic::ticks();
        let mut all = alloc::vec!["actualizeaza"];
        all.extend_from_slice(args);
        let id = proc::spawn_path("/bin/actualizeaza", &all).expect("test: /bin/actualizeaza");
        let code = proc::wait_child(id);
        let ms = (arch::x86_64::apic::ticks() - start) * 1000 / arch::x86_64::apic::HZ;
        info!("test: actualizeaza ({}) a iesit cu codul {} in {} ms", what, code, ms);
        code
    };
    let run = |token: Option<&[u8]>, what: &str| run_with(token, &[], what);
    assert!(run(None, "fara token") == 1, "test: fara token trebuia sa pice");
    // An update that stopped between "old -> .vechi" and ".nou -> name".
    fs::rename("/disk/boot/initrd.tar", "/disk/boot/initrd.tar.vechi").expect("test: redenumire");
    assert!(run(Some(b"tok-stricat\n"), "suma gresita") == 1, "test: suma gresita trebuia sa pice");
    assert!(fs::read_all("/disk/boot/kernel").ok() == Some(old_kernel.clone()), "test: nucleul vechi a fost atins");
    assert!(fs::read_all("/disk/boot/initrd.tar").is_ok_and(|d| d == b"initrd vechi\n"), "test: initrd.tar nu a fost refacut");
    for f in ["/disk/boot/kernel.nou", "/disk/EFI/BOOT/BOOTX64.EFI.nou", "/disk/boot/initrd.tar.vechi"] {
        assert!(fs::kind(f).is_err(), "test: {} a ramas pe disc", f);
    }
    // P6-TUF-25: only releases signed with the project's key (here the test key in /etc/cheie-actualizari.pub).
    assert!(run(Some(b"tok-nesemnat"), "fara semnatura") == 1, "test: o versiune nesemnata trebuia refuzata");
    assert!(run(Some(b"tok-strain"), "semnatura straina") == 1, "test: o semnatura straina trebuia refuzata");
    assert!(fs::read_all("/disk/boot/kernel").ok() == Some(old_kernel.clone()), "test: o versiune refuzata a atins nucleul");
    let _ = fs::create("/disk/VERSIUNE", fs::Kind::File); // a real stick always has it (the copy in boot/vechi/ needs all three)
    fs::write("/disk/VERSIUNE", 0, b"commit test-dinainte\n").expect("test: VERSIUNE");
    assert!(run(Some(b"tok-bun\n"), "actualizare") == 0, "test: actualizarea a esuat");
    assert!(fs::read_all("/disk/ACTUALIZARE.toml").is_ok_and(|m| m.starts_with(b"versiune = 42\n")), "test: ACTUALIZARE.toml lipseste");
    // P6-50: the running version kept in boot/vechi/, the next boot marked as a trial.
    assert!(fs::read_all("/disk/boot/vechi/kernel").ok() == Some(old_kernel.clone()), "test: boot/vechi/kernel nu e nucleul vechi");
    assert!(fs::read_all("/disk/boot/incercare.txt").is_ok_and(|m| m.starts_with(b"de-incercat\nos-42")), "test: marcajul de incercare lipseste");
    info!("test: actualizare: versiunea veche pastrata in boot/vechi/, marcaj de-incercat os-42");
    let kept_is_old = || fs::read_all("/disk/boot/vechi/kernel").ok() == Some(old_kernel.clone());
    assert!(run(Some(b"tok-bun"), "a doua oara") == 0, "test: a doua rulare a esuat");
    // P6-75 (C-105): an exact release: one that does not exist changes nothing; os-42 is already there.
    assert!(run_with(Some(b"tok-bun"), &["--versiune", "os-41"], "versiune inexistenta") == 1, "test: os-41 trebuia sa pice");
    assert!(run_with(Some(b"tok-bun"), &["--versiune", "42"], "versiune scrisa gresit") == 1, "test: `42` trebuia refuzat");
    assert!(run_with(Some(b"tok-bun"), &["--versiune", "os-42"], "versiunea os-42") == 0, "test: --versiune os-42 a esuat");
    assert!(fs::read_all("/disk/boot/kernel").is_ok_and(|k| k.len() == 1_300_007), "test: --versiune a stricat nucleul");
    // P6-550: an unsigned version already on the stick is no error when asked for by name (nothing is taken); else refused.
    assert!(run_with(Some(b"tok-nesemnat"), &["--versiune", "os-42"], "nesemnata, deja pe stick") == 0, "test: versiunea nesemnata de pe stick");
    assert!(run_with(Some(b"tok-nesemnat"), &["--semnat", "--versiune", "os-42"], "nesemnata, ceruta semnata") == 1, "test: --semnat cu o versiune nesemnata");
    assert!(run_with(Some(b"tok-nesemnat"), &["--versiune", "os-42", "--forteaza"], "nesemnata, fortata") == 1, "test: --forteaza a luat o versiune nesemnata");
    assert!(fs::read_all("/disk/boot/kernel").is_ok_and(|k| k != old_kernel && k.len() == 1_300_007), "test: nucleul nu e cel nou");
    // P6-TUF-25: no silent downgrade (os-40 after os-42), only when asked by name; no jump over `minim`.
    assert!(run(Some(b"tok-vechi"), "versiune mai veche") == 1, "test: coborarea la os-40 trebuia refuzata");
    assert!(run(Some(b"tok-sarit"), "minim nerespectat") == 1, "test: os-43 cere minim 43");
    assert!(run_with(Some(b"tok-vechi"), &["--versiune", "os-40"], "intoarcere ceruta") == 0, "test: --versiune os-40 a esuat");
    assert!(fs::read_all("/disk/ACTUALIZARE.toml").is_ok_and(|m| m.starts_with(b"versiune = 40\n")), "test: os-40 nu e pe stick");
    assert!(run(Some(b"tok-bun"), "inapoi la os-42") == 0, "test: inapoi la os-42 a esuat");
    // P6-550: none of these versions ever started: boot/vechi/ still holds the one that runs.
    assert!(kept_is_old(), "test: boot/vechi/ a pierdut versiunea buna");
    info!("test: actualizare: versiuni nepornite inlocuite, in boot/vechi/ a ramas cea buna");
    // P6-TUF-25 step 2: the background check (`actualizeaza --automat`): never while busy, nothing without the key,
    // a big release only announced, a security fix installed by itself unless the policy says `intreaba`.
    let put = |p: &str, data: &[u8]| {
        let _ = fs::remove(p);
        fs::create(p, fs::Kind::File).expect("test: fisier");
        fs::write(p, 0, data).expect("test: fisier");
    };
    let version_is = |v: &[u8]| fs::read_all("/disk/VERSIUNE").is_ok_and(|x| x.starts_with(v));
    assert!(revenire::check_once("/disk").is_none(), "test: cu versiunea os-42 in incercare nu trebuia sa verifice");
    // P6-550: not during a trial; not a version that failed here, unless asked for by name; `--semnat` needs the key.
    put("/disk/boot/incercare.txt", b"in-incercare\nos-42\n");
    assert!(run(Some(b"tok-securitate"), "in timpul incercarii") == 1 && version_is(b"commit test-actualizare-42"), "test: actualizare in timpul incercarii");
    put("/disk/boot/picata.txt", b"os-45\n");
    put("/disk/boot/incercare.txt", b"de-incercat\nos-42\n");
    assert!(run(Some(b"tok-securitate"), "versiune picata") == 0 && version_is(b"commit test-actualizare-42"), "test: versiunea picata s-a luat singura");
    fs::remove("/disk/boot/picata.txt").expect("test: picata.txt");
    fs::remove("/disk/boot/incercare.txt").expect("test: marcajul");
    let _ = fs::create("/disk/auto", fs::Kind::Dir);
    put("/disk/auto/teste.txt", b"stare\n");
    assert!(revenire::check_once("/disk").is_none(), "test: cu auto/teste.txt nu trebuia sa verifice");
    fs::remove("/disk/auto/teste.txt").expect("test: teste.txt");
    put("/etc/update-test.token", b"tok-securitate");
    let no_key = b"host = test.cyber.local\nport = 18445\naddress = 10.0.2.2\ntoken = /etc/update-test.token\ndir = /disk\ncheie = /etc/nu-exista.pub\n";
    put("/etc/update.conf", no_key);
    assert!(run_with(Some(b"tok-securitate"), &["--semnat"], "semnat fara cheie") == 1 && version_is(b"commit test-actualizare-42"), "test: --semnat fara cheie");
    assert!(revenire::check_once("/disk") == Some(0) && version_is(b"commit test-actualizare-42"), "test: fara cheie nu trebuia nimic");
    put("/etc/update.conf", conf);
    put("/etc/update-test.token", b"tok-mare");
    assert!(revenire::check_once("/disk") == Some(0), "test: verificarea os-44 a esuat");
    assert!(version_is(b"commit test-actualizare-42"), "test: versiunea mare s-a instalat singura");
    assert!(fs::read_all("/disk/actualizare-disponibila.txt").is_ok_and(|a| a.starts_with(b"os-44\nmare\n")), "test: os-44 nu e anuntata");
    let _ = fs::create("/disk/config", fs::Kind::Dir);
    put("/disk/config/settings.toml", b"actualizari_securitate = \"intreaba\"\n");
    put("/etc/update-test.token", b"tok-securitate");
    assert!(revenire::check_once("/disk") == Some(0) && version_is(b"commit test-actualizare-42"), "test: cu `intreaba` s-a instalat");
    assert!(fs::read_all("/disk/actualizare-disponibila.txt").is_ok_and(|a| a.starts_with(b"os-45\nsecuritate\n")), "test: os-45 nu e anuntata");
    fs::remove("/disk/config/settings.toml").expect("test: setarile");
    put("/disk/actualizare-sarita.txt", b"os-45\n"); // Setari > Actualizari > Sari
    assert!(revenire::check_once("/disk") == Some(0) && version_is(b"commit test-actualizare-42"), "test: os-45 sarita s-a instalat");
    fs::remove("/disk/actualizare-sarita.txt").expect("test: sarita");
    assert!(revenire::check_once("/disk") == Some(0), "test: reparatia os-45 a esuat");
    assert!(version_is(b"commit test-actualizare-45"), "test: reparatia de securitate nu s-a instalat singura");
    assert!(fs::kind("/disk/actualizare-disponibila.txt").is_err(), "test: anuntul a ramas dupa instalare");
    assert!(fs::read_all("/disk/boot/incercare.txt").is_ok_and(|m| m.starts_with(b"de-incercat\nos-45")), "test: os-45 nu e in incercare");
    info!("test: actualizare in fundal: ocupat = nimic, fara cheie = nimic, mare = anuntata, securitate = instalata singura");
    fs::remove("/disk/boot/incercare.txt").expect("test: marcajul");
    // P6-550: on a stick whose kernel works with the graphics card, the release's kernel of the same kind (over 12 MiB).
    put("/disk/boot/kernel", b"nucleu vechi cu gardul Bus Master in el");
    assert!(run_with(Some(b"tok-bun"), &["--semnat", "--versiune", "os-42"], "nucleul placii") == 0, "test: nucleul placii a esuat");
    assert!(fs::read_all("/disk/boot/kernel").is_ok_and(|k| k.len() > 12 * 1024 * 1024 && k[65_530..].starts_with(b"gardul Bus Master")), "test: nu e nucleul placii");
    assert!(fs::read_all("/disk/boot/vechi/kernel").is_ok_and(|k| k.starts_with(b"nucleu vechi cu gardul")), "test: nucleul placii vechi nu e pastrat");
    fs::remove("/disk/boot/incercare.txt").expect("test: marcajul");
    // P6-553: on the own disk the starter is ours: an update replaces Limine (EFI/cyber/limine.efi), never the starter, and
    // boot/vechi/ gets the Limine and the configuration that start the old version.
    let small = fs::read_all("/disk/boot/vechi/kernel").expect("test: nucleul pastrat");
    put("/disk/boot/kernel", b"nucleu mic");
    let _ = fs::create("/disk/EFI/cyber", fs::Kind::Dir);
    put("/disk/EFI/cyber/limine.efi", b"Limine de dinainte");
    put("/disk/EFI/BOOT/BOOTX64.EFI", b"pornitorul nostru");
    put("/disk/boot/pornitor.txt", b"noua os-42\n");
    let (conf_path, kept_conf) = ("/disk/boot/limine/limine.conf", "/disk/boot/vechi/limine.conf");
    let release_conf = fs::read_all(conf_path).expect("test: limine.conf");
    put(conf_path, b"timeout: 0\ndefault_entry: 2\n\n/Cyber Universe OS\n    path: boot():/boot/kernel\n    module_path: boot():/boot/initrd.tar\n\n/Windows\n    protocol: efi_boot_entry\n");
    assert!(run_with(Some(b"tok-bun"), &["--versiune", "os-42", "--forteaza"], "discul cu pornitor") == 0, "test: actualizarea discului cu pornitor");
    let is = |p: &str, want: &[u8]| fs::read_all(p).is_ok_and(|d| d == want);
    assert!(is("/disk/EFI/BOOT/BOOTX64.EFI", b"pornitorul nostru"), "test: pornitorul a fost inlocuit");
    assert!(is("/disk/boot/vechi/limine.efi", b"Limine de dinainte") && is("/disk/boot/vechi/kernel", b"nucleu mic"), "test: boot/vechi/ nu e intreg");
    assert!(is(kept_conf, b"timeout: 0\n\n/Cyber Universe OS\n    path: boot():/boot/vechi/kernel\n    module_path: boot():/boot/vechi/initrd.tar\n\n"), "test: boot/vechi/limine.conf: {:?}", fs::read_all(kept_conf).map(|d| alloc::string::String::from_utf8_lossy(&d).into_owned()));
    assert!(is(conf_path, &release_conf) && fs::kind("/disk/boot/pornitor.txt").is_err(), "test: limine.conf / pornitor.txt");
    let new_limine = fs::read_all("/disk/EFI/cyber/limine.efi").expect("test: limine.efi");
    assert!(new_limine.len() == 210_000 && fs::read_all("/disk/boot/incercare.txt").is_ok_and(|m| m.starts_with(b"de-incercat\nos-42")), "test: limine.efi nu e cel nou");
    // Run from boot/vechi/ because boot/ is not whole: the good copy is not replaced by what is left there.
    fs::remove("/disk/boot/incercare.txt").expect("test: marcajul");
    fs::remove("/disk/boot/initrd.tar").expect("test: initrd.tar");
    put("/disk/boot/kernel", b"ramasita");
    assert!(run_with(Some(b"tok-bun"), &["--versiune", "os-42", "--forteaza"], "boot/ neintreg") == 0 && is("/disk/boot/vechi/kernel", b"nucleu mic"), "test: boot/vechi/ pierduta");
    info!("test: actualizare: discul cu pornitor: Limine inlocuit, pornitorul neatins, boot/vechi/ poate porni singura OK");
    // As it was for the checks after this one.
    for f in ["/disk/EFI/cyber/limine.efi", "/disk/EFI/cyber", "/disk/boot/vechi/limine.efi", kept_conf, "/disk/boot/incercare.txt"] {
        fs::remove(f).expect("test: curatenie");
    }
    put("/disk/EFI/BOOT/BOOTX64.EFI", &new_limine);
    put("/disk/boot/kernel", b"nucleu vechi cu gardul Bus Master in el");
    put("/disk/boot/vechi/kernel", &small);
    assert!(run_with(Some(b"tok-bun"), &["--semnat", "--versiune", "os-42", "--forteaza"], "nucleul placii, din nou") == 0, "test: nucleul placii, din nou");
    fs::remove("/disk/boot/incercare.txt").expect("test: marcajul");
    // The small test disk has no room for a second large kernel next to its copy: refused, nothing lost, nothing left behind.
    assert!(run_with(Some(b"tok-bun"), &["--versiune", "os-42", "--forteaza"], "disc plin") == 1, "test: discul plin trebuia sa opreasca actualizarea");
    assert!(fs::read_all("/disk/boot/vechi/kernel").is_ok_and(|k| k.starts_with(b"nucleu vechi cu gardul")), "test: discul plin a stricat boot/vechi/");
    assert!(fs::read_all("/disk/boot/kernel").is_ok_and(|k| k.len() > 12 * 1024 * 1024), "test: discul plin a stricat nucleul");
    assert!(fs::kind("/disk/boot/vechi/kernel.nou").is_err() && fs::kind("/disk/boot/kernel.nou").is_err(), "test: au ramas fisiere .nou");
    info!("test: actualizare: nucleul placii (peste 12 MiB) inlocuit cu unul de acelasi fel, cel vechi pastrat si cu discul plin OK");
    put("/disk/boot/kernel", b"nucleu obisnuit");
    assert!(run_with(Some(b"tok-bun"), &["--versiune", "os-42", "--forteaza"], "inapoi la os-42 cerut") == 0, "test: --versiune os-42 a esuat");
    info!("test: actualizarea OK (fara token refuzat, suma gresita fara schimbari, copie veche refacuta, la zi a doua oara, --versiune)");
}

/// Sending files to GitHub (P6-09): /bin/gh-trimite against the imitation of the contents API
/// (tools/ghpush-test-server.py): no token, a wrong token, a new file (diacritics), the same again (nothing sent),
/// an existing file (its sha must be sent), a name with a space, a 300 KB file, a path with "..".
/// P6-463 (C-200): the emergency stop through the hub, against the GitHub imitation (tools/ghpush-test-server.py, which
/// holds `live/urgenta.md` with an old `gata` line, a wrong level and a level-1 request). The three levels, a copied
/// number, a foreign level, no token, the hub not reachable; "the restart" is a log line in this build.
#[cfg(feature = "test-urgenta")]
fn test_urgenta() {
    use shell::urgenta;
    use core::sync::atomic::Ordering;
    assert!(net::wait_ready(5000), "test: DHCP nu a dat nicio adresa");
    add_test_root();
    let put = |path: &str, data: &[u8]| {
        let _ = fs::remove(path);
        fs::create(path, fs::Kind::File).expect("test: fisier");
        fs::write(path, 0, data).expect("test: fisier");
    };
    let _ = fs::create("/etc/hub", fs::Kind::Dir);
    let conf = b"host = test.cyber.local\nport = 18447\naddress = 10.0.2.2\ntoken = /etc/github.token\nhub = Adriancu91/note-test\n";
    put("/etc/github.conf", conf);
    let _ = fs::remove("/etc/github.token");
    // No token: the boot line says the board is NOT covered.
    let st = urgenta::test_boot_check();
    assert!(st.contains("NU e activa") && st.contains("github.token"), "test: urgenta: fara token: {}", st);
    put("/etc/github.token", b"tok-gh\n");
    // The hub not reachable (a closed port): the round says so, nothing taken.
    put("/etc/github.conf", b"host = test.cyber.local\nport = 18999\naddress = 10.0.2.2\ntoken = /etc/github.token\nhub = Adriancu91/note-test\n");
    assert!(urgenta::test_round().is_err() && !urgenta::stop_asked(), "test: urgenta: hub-ul de negasit");
    info!("test: urgenta: fara token si fara hub: mesajul de la pornire, nimic luat OK");
    put("/etc/github.conf", conf);
    let hub = |what: &str| -> alloc::string::String {
        let _ = fs::remove("/etc/u.md");
        let id = proc::spawn_path("/bin/gh-ia", &["gh-ia", "--hub-ia", "live/urgenta.md", "/etc/u.md"]).expect("test: /bin/gh-ia");
        assert!(proc::wait_child(id) == 0, "test: urgenta: gh-ia ({})", what);
        alloc::string::String::from_utf8_lossy(&fs::read_all("/etc/u.md").unwrap()).into_owned()
    };
    let line = |md: &str, nr: u32| -> alloc::string::String {
        alloc::string::String::from(md.lines().find(|l| l.starts_with(&alloc::format!("- {} \u{b7} ", nr))).unwrap_or(""))
    };
    // Level 1 while a board command runs: taken, the stop asked, nothing ends until the board is free.
    let board = net::telecomanda::board_busy();
    urgenta::test_round().expect("test: urgenta: runda 1");
    assert!(urgenta::stop_asked(), "test: urgenta: nivelul 1 nu a cerut oprirea");
    let md = hub("runda 1");
    assert!(line(&md, 1).contains("gata") && line(&md, 1).contains("rezultat: ok"), "test: urgenta: randul vechi atins: {}", line(&md, 1));
    assert!(line(&md, 2).starts_with("- 2 \u{b7} refuzat \u{b7} opreste-tot") && line(&md, 2).contains("nivel necunoscut"), "test: urgenta: nivel gresit: {}", line(&md, 2));
    assert!(line(&md, 3).starts_with("- 3 \u{b7} preluat \u{b7} opreste \u{b7} proba nivel 1 \u{b7} "), "test: urgenta: preluat: {}", line(&md, 3));
    urgenta::test_tick();
    assert!(urgenta::RESTARTS.load(Ordering::Acquire) == 0 && urgenta::stop_asked(), "test: urgenta: oprit cu placa ocupata");
    drop(board);
    urgenta::test_tick();
    assert!(urgenta::RESTARTS.load(Ordering::Acquire) == 1 && !urgenta::stop_asked(), "test: urgenta: nivelul 1 nu s-a incheiat");
    let md = hub("nivelul 1 gata");
    assert!(line(&md, 3).starts_with("- 3 \u{b7} gata \u{b7} opreste") && line(&md, 3).contains("rezultat: oprire sigura"), "test: urgenta: gata 3: {}", line(&md, 3));
    info!("test: urgenta: nivelul 1 (opreste): preluat, asteapta placa, gata, repornire OK");
    // The centre's next requests: a copied number (3 again), an old number (1), level 2, level 3, foreign text.
    let mut next = md.clone();
    next.push_str("- 1 \u{b7} nou \u{b7} opreste \u{b7} numar vechi\n- 3 \u{b7} nou \u{b7} opreste \u{b7} rand copiat\n");
    next.push_str("- 4 \u{b7} nou \u{b7} opreste-acum \u{b7} proba nivel 2\n- 5 \u{b7} nou \u{b7} reporneste \u{b7} proba nivel 3\n");
    next.push_str("- 6 \u{b7} nou \u{b7} shutdown \u{b7} text strain\n");
    put("/etc/u-nou.md", next.as_bytes());
    let id = proc::spawn_path("/bin/gh-trimite", &["gh-trimite", "/etc/u-nou.md", "Adriancu91/note-test", "live/urgenta.md", "centrul"]).expect("test: gh-trimite");
    assert!(proc::wait_child(id) == 0, "test: urgenta: centrul nu a scris cererile");
    urgenta::test_round().expect("test: urgenta: runda 2");
    // In this build "the restart" returns, so one round met levels 2 and 3 (on the board the first one restarts).
    assert!(urgenta::RESTARTS.load(Ordering::Acquire) == 3, "test: urgenta: nivelurile 2 si 3: {} reporniri", urgenta::RESTARTS.load(Ordering::Acquire));
    let md = hub("runda 2");
    // The first line of a number counts: the old `- 1 · gata` and `- 3 · gata` stay, the copies below them are ignored.
    assert!(line(&md, 1).contains("rezultat: ok") && line(&md, 3).contains("rezultat: oprire sigura"), "test: urgenta: copiile au atins randurile");
    assert!(md.contains("- 1 \u{b7} nou \u{b7} opreste \u{b7} numar vechi\n") && md.contains("- 3 \u{b7} nou \u{b7} opreste \u{b7} rand copiat\n"), "test: urgenta: a doua linie a unui numar");
    assert!(line(&md, 4).starts_with("- 4 \u{b7} gata \u{b7} opreste-acum") && line(&md, 4).contains("fara punct de control nou"), "test: urgenta: nivelul 2: {}", line(&md, 4));
    assert!(line(&md, 5).starts_with("- 5 \u{b7} nou \u{b7} reporneste"), "test: urgenta: nivelul 3 nu asteapta hub-ul: {}", line(&md, 5));
    assert!(line(&md, 6).starts_with("- 6 \u{b7} refuzat \u{b7} shutdown"), "test: urgenta: text strain: {}", line(&md, 6));
    // The next boot in the OS: level 3 marked `gata` from the journal; nothing runs again.
    urgenta::test_round().expect("test: urgenta: runda 3");
    assert!(urgenta::RESTARTS.load(Ordering::Acquire) == 3, "test: urgenta: o cerere a rulat de doua ori");
    let md = hub("runda 3");
    assert!(line(&md, 5).starts_with("- 5 \u{b7} gata \u{b7} reporneste") && line(&md, 5).contains("dupa repornire"), "test: urgenta: nivelul 3 dupa repornire: {}", line(&md, 5));
    // A number put back to `nou` after it ran (a copy) is refused, never run again.
    let again = md.replace(&line(&md, 4), "- 4 \u{b7} nou \u{b7} opreste-acum \u{b7} copiat din nou");
    put("/etc/u-nou.md", again.as_bytes());
    let id = proc::spawn_path("/bin/gh-trimite", &["gh-trimite", "/etc/u-nou.md", "Adriancu91/note-test", "live/urgenta.md", "centrul"]).expect("test: gh-trimite");
    assert!(proc::wait_child(id) == 0);
    urgenta::test_round().expect("test: urgenta: runda 4");
    let md = hub("runda 4");
    assert!(urgenta::RESTARTS.load(Ordering::Acquire) == 3 && line(&md, 4).starts_with("- 4 \u{b7} refuzat") && line(&md, 4).contains("deja folosit"), "test: urgenta: copie dupa gata: {}", line(&md, 4));
    let journal = alloc::string::String::from_utf8_lossy(&fs::read_all("/etc/hub/urgenta.txt").unwrap()).into_owned();
    info!("test: urgenta: jurnalul de pe stick:\n{}", journal);
    assert!(journal.lines().count() == 5, "test: urgenta: jurnalul are {} randuri", journal.lines().count());
    info!("test: urgenta: nivelul 2 (opreste-acum), nivelul 3 (reporneste, gata dupa repornire), numar vechi, rand copiat, text strain OK");
    // P6-582 (C-206 p. 6): the same levels through the bridge (`opreste-urgent`): nothing at work = refused; level 1 waits for
    // the board, then ends with a restart; a second stop during the first is refused; level 2 ends at once. The hub file is
    // not written (no number); the stick journal gets `punte ...` lines.
    let wait_restarts = |n: u32, what: &str| {
        let until = time::since_boot_us().unwrap_or(0) + 15_000_000;
        while urgenta::RESTARTS.load(Ordering::Acquire) < n && time::since_boot_us().unwrap_or(0) < until {
            sched::sleep_ms(100);
        }
        assert!(urgenta::RESTARTS.load(Ordering::Acquire) == n, "test: urgenta: punte: {}: {} reporniri", what, urgenta::RESTARTS.load(Ordering::Acquire));
    };
    let r = urgenta::from_bridge(false, "proba punte");
    assert!(matches!(r, Err(ref w) if w.contains("nimic nu lucreaza")), "test: urgenta: punte fara lucru: {:?}", r);
    let board = net::telecomanda::board_busy();
    let r = urgenta::from_bridge(false, "proba punte nivel 1");
    assert!(matches!(r, Ok(ref t) if t.contains("nivelul 1")), "test: urgenta: punte nivelul 1: {:?}", r);
    let r2 = urgenta::from_bridge(true, "a doua");
    assert!(matches!(r2, Err(ref w) if w.contains("deja")), "test: urgenta: punte: a doua oprire: {:?}", r2);
    sched::sleep_ms(3_500);
    assert!(urgenta::stop_asked() && urgenta::RESTARTS.load(Ordering::Acquire) == 3, "test: urgenta: punte: nivelul 1 nu asteapta placa");
    drop(board);
    wait_restarts(4, "nivelul 1");
    assert!(!urgenta::stop_asked(), "test: urgenta: punte: nivelul 1 nu s-a incheiat");
    let board = net::telecomanda::board_busy();
    let r = urgenta::from_bridge(true, "proba punte nivel 2");
    assert!(matches!(r, Ok(ref t) if t.contains("nivelul 2")), "test: urgenta: punte nivelul 2: {:?}", r);
    drop(board);
    wait_restarts(5, "nivelul 2");
    let md = hub("punte");
    assert!(!md.contains("proba punte"), "test: urgenta: puntea a scris in hub");
    let journal = alloc::string::String::from_utf8_lossy(&fs::read_all("/etc/hub/urgenta.txt").unwrap()).into_owned();
    let bridge: alloc::vec::Vec<&str> = journal.lines().filter(|l| l.starts_with("punte ")).collect();
    info!("test: urgenta: punte: jurnalul:\n{}", bridge.join("\n"));
    assert!(bridge.len() == 4 && bridge[0].starts_with("punte opreste incepe") && bridge[1].starts_with("punte gata") && bridge[2].starts_with("punte opreste-acum incepe") && bridge[3].contains("fara punct de control nou"), "test: urgenta: punte: jurnalul: {:?}", bridge);
    info!("test: urgenta: prin punte (C-206 p. 6): fara lucru refuzat, nivelul 1 asteapta placa, a doua oprire refuzata, nivelul 2, hub-ul neatins OK");
    info!("test: oprirea de urgenta prin hub (C-200) OK");
}

#[cfg(feature = "test-ghpush")]
fn test_ghpush() {
    assert!(net::wait_ready(5000), "test: DHCP nu a dat nicio adresa");
    add_test_root();
    let put = |path: &str, data: &[u8]| {
        let _ = fs::remove(path);
        fs::create(path, fs::Kind::File).expect("test: fisier");
        fs::write(path, 0, data).expect("test: fisier");
    };
    put("/etc/github.conf", b"host = test.cyber.local\nport = 18447\naddress = 10.0.2.2\ntoken = /etc/github.token\n");
    put("/etc/nota.txt", "nota din Cyber Universe, cu diacritice: \u{103}\u{ee}\u{219}\u{21b}\n".as_bytes());
    let big: alloc::vec::Vec<u8> = (0..300_000u32).map(|i| (i.wrapping_mul(2654435761) >> 13) as u8).collect();
    put("/etc/mare.bin", &big);
    let run = |token: Option<&[u8]>, args: &[&str], what: &str| {
        let _ = fs::remove("/etc/github.token");
        if let Some(t) = token {
            put("/etc/github.token", t);
        }
        let mut all = alloc::vec!["gh-trimite"];
        all.extend_from_slice(args);
        let id = proc::spawn_path("/bin/gh-trimite", &all).expect("test: /bin/gh-trimite");
        let code = proc::wait_child(id);
        info!("test: gh-trimite ({}) a iesit cu codul {}", what, code);
        code
    };
    const R: &str = "Adriancu91/note-test";
    let good = Some(&b"tok-gh\n"[..]);
    assert!(run(None, &["/etc/nota.txt", R, "note/azi.txt"], "fara token") == 1);
    assert!(run(Some(b"tok-rau"), &["/etc/nota.txt", R, "note/azi.txt"], "token gresit") == 1);
    assert!(run(good, &["/etc/nota.txt", R, "note/azi.txt"], "fisier nou") == 0);
    assert!(run(good, &["/etc/nota.txt", R, "note/azi.txt"], "la fel") == 0);
    assert!(run(good, &["/etc/nota.txt", R, "note/vechi.txt", "Nota", "actualizata"], "fisier existent") == 0);
    assert!(run(good, &["/etc/nota.txt", R, "note/cu spatiu.txt"], "nume cu spatiu") == 0);
    assert!(run(good, &["/etc/mare.bin", R, "date/mare.bin"], "300 KB") == 0);
    assert!(run(good, &["/etc/nota.txt", R, "../afara.txt"], "cale cu ..") == 1);
    info!("test: trimiterea pe GitHub OK");
    // P6-52: gh-ia takes files back (the token from the last run is still in /etc/github.token).
    let take = |args: &[&str], what: &str| {
        let mut all = alloc::vec!["gh-ia"];
        all.extend_from_slice(args);
        let id = proc::spawn_path("/bin/gh-ia", &all).expect("test: /bin/gh-ia");
        let code = proc::wait_child(id);
        info!("test: gh-ia ({}) a iesit cu codul {}", what, code);
        code
    };
    assert!(take(&[R, "date/mare.bin", "/etc/mare-inapoi.bin"], "300 KB") == 0);
    assert!(fs::read_all("/etc/mare-inapoi.bin").ok() == Some(big.clone()), "test: gh-ia: mare.bin difera");
    assert!(take(&[R, "date/mare.bin", "/etc/mare-inapoi.bin"], "la fel") == 0);
    assert!(take(&[R, "note/cu spatiu.txt", "/etc/nota-inapoi.txt"], "nume cu spatiu") == 0);
    assert!(fs::read_all("/etc/nota-inapoi.txt").ok() == fs::read_all("/etc/nota.txt").ok(), "test: gh-ia: nota difera");
    assert!(take(&[R, "note/lipsa.txt", "/etc/lipsa.txt"], "fisier lipsa") == 1 && fs::kind("/etc/lipsa.txt").is_err());
    assert!(take(&[R, "../afara.txt", "/etc/x.txt"], "cale cu ..") == 1);
    info!("test: luarea de pe GitHub OK");
    // P6-61 (C-84 item 1): the reports go to the hub by themselves, each once (list `trimise.txt` next to them).
    put("/etc/github.conf", b"host = test.cyber.local\nport = 18447\naddress = 10.0.2.2\ntoken = /etc/github.token\nhub = Adriancu91/note-test\n");
    let _ = fs::create("/etc/raport", fs::Kind::Dir);
    put("/etc/raport/gpu-jurnal-001.txt", b"gpu: lant: jurnal de proba\n");
    put("/etc/raport/20261106-1.txt", b"== raport de proba ==\n");
    let reports = |what: &str| {
        let id = proc::spawn_path("/bin/gh-trimite", &["gh-trimite", "--rapoarte", "/etc/raport"]).expect("test: /bin/gh-trimite");
        let code = proc::wait_child(id);
        info!("test: gh-trimite --rapoarte ({}) a iesit cu codul {}", what, code);
        code
    };
    let _ = fs::remove("/etc/github.token");
    shell::raport::send_to_hub(); // the kernel's path: no token -> says so, nothing sent
    assert!(reports("fara token") == 2 && fs::kind("/etc/raport/trimise.txt").is_err(), "test: --rapoarte fara token");
    put("/etc/github.token", b"tok-gh\n");
    assert!(reports("doua noi") == 0);
    let ledger = || alloc::string::String::from_utf8(fs::read_all("/etc/raport/trimise.txt").unwrap_or_default()).unwrap_or_default();
    assert!(ledger().lines().count() == 2, "test: trimise.txt trebuie sa aiba 2 randuri: {:?}", ledger());
    assert!(reports("nimic nou") == 0 && ledger().lines().count() == 2);
    put("/etc/raport/gpu-jurnal-002.txt", b"gpu: lant: al doilea jurnal\n");
    shell::raport::send_to_hub(); // the kernel's path with a token: only the new one
    let l = ledger();
    assert!(l.lines().count() == 3, "test: trimise.txt trebuie sa aiba 3 randuri: {:?}", l);
    let dest = l.lines().find(|x| x.starts_with("gpu-jurnal-002.txt -> rezultate/os-automat/")).and_then(|x| x.split(" -> ").nth(1)).expect("test: rand in trimise.txt");
    assert!(take(&[R, dest, "/etc/jurnal-inapoi.txt"], "raport trimis") == 0);
    assert!(fs::read_all("/etc/jurnal-inapoi.txt").ok().as_deref() == Some(&b"gpu: lant: al doilea jurnal\n"[..]), "test: raportul din hub difera");
    // P6-86 (C-117): from an `analiza` folder only the redacted inventory and the short report leave.
    for d in ["/etc/raport/uhl", "/etc/raport/uhl/Test-PC", "/etc/raport/uhl/Test-PC/20261112-2340"] {
        let _ = fs::create(d, fs::Kind::Dir);
    }
    put("/etc/raport/uhl/Test-PC/20261112-2340/inventory.json", b"{\"serial\":\"SERIE-SECRETA\"}");
    put("/etc/raport/uhl/Test-PC/20261112-2340/inventory.redacted.json", b"{\"serial\":\"[ascuns]\"}");
    put("/etc/raport/uhl/Test-PC/20261112-2340/report.txt", b"analiza de proba\n");
    assert!(reports("uhl") == 0);
    let l = ledger();
    assert!(l.lines().count() == 5 && !l.contains("inventory.json ->"), "test: uhl: trimise.txt: {:?}", l);
    let dest = l.lines().find(|x| x.starts_with("uhl/Test-PC/20261112-2340/inventory.redacted.json -> ")).and_then(|x| x.split(" -> ").nth(1)).expect("test: uhl in trimise.txt");
    assert!(dest.ends_with("/uhl/Test-PC/20261112-2340/inventory.redacted.json"), "test: uhl: cale in hub {}", dest);
    assert!(take(&[R, dest, "/etc/uhl-inapoi.json"], "uhl trimis") == 0);
    assert!(fs::read_all("/etc/uhl-inapoi.json").ok().as_deref() == Some(&b"{\"serial\":\"[ascuns]\"}"[..]), "test: uhl: continut");
    assert!(reports("uhl nimic nou") == 0 && ledger().lines().count() == 5);
    info!("test: analiza: doar inventarul fara serii si raportul au plecat in hub OK");
    // P6-499: a board journal over 1 MiB goes shortened (start + end), instead of failing at every send.
    let long: alloc::string::String = (0..60_000).map(|i| alloc::format!("[{:>10}] gpu: rand de jurnal\n", i)).collect();
    put("/etc/raport/gpu-jurnal-003.txt", long.as_bytes());
    assert!(long.len() > 1 << 20 && reports("jurnal lung") == 0 && ledger().lines().count() == 6, "test: jurnal lung netrimis");
    let l = ledger();
    let dest = l.lines().find(|x| x.starts_with("gpu-jurnal-003.txt -> ")).and_then(|x| x.split(" -> ").nth(1)).expect("test: jurnal lung in trimise.txt");
    assert!(take(&[R, dest, "/etc/lung-inapoi.txt"], "jurnal lung") == 0);
    let back = alloc::string::String::from_utf8(fs::read_all("/etc/lung-inapoi.txt").expect("test: jurnal lung inapoi")).expect("test: jurnal lung: text");
    let (head, rest) = back.split_once("\n== gh-trimite: raport de ").expect("test: jurnal lung: randul care spune ce lipseste");
    let (note, tail) = rest.split_once(" ==\n\n").expect("test: jurnal lung: capatul randului");
    let missing: usize = note.split_once("lipsesc ").and_then(|x| x.1.split(' ').next()).and_then(|x| x.parse().ok()).expect("test: jurnal lung: octetii lipsa");
    assert!(back.len() <= 1 << 20 && long.starts_with(head) && long.ends_with(tail), "test: jurnal lung: continutul");
    assert!(head.ends_with('\n') && tail.starts_with('[') && head.len() + missing + tail.len() == long.len(), "test: jurnal lung: socoteala");
    assert!(reports("jurnal lung, a doua oara") == 0 && ledger().lines().count() == 6);
    info!("test: jurnalul de {} KiB a plecat scurtat la {} KiB OK", long.len() >> 10, back.len() >> 10);
    let _ = fs::remove("/etc/raport/gpu-jurnal-003.txt");
    info!("test: rapoartele pleaca singure in hub OK");
    // P6-61 (C-84 item 2): `gh-ia --hub` reads the hub (here the test repository, `hub =` above) and only shows.
    let hub = |args: &[&str], what: &str| {
        let mut all = alloc::vec!["gh-ia", "--hub"];
        all.extend_from_slice(args);
        let id = proc::spawn_path("/bin/gh-ia", &all).expect("test: /bin/gh-ia");
        let code = proc::wait_child(id);
        info!("test: hub ({}) a iesit cu codul {}", what, code);
        code
    };
    assert!(hub(&[], "comenzi") == 0);
    assert!(hub(&["stare"], "stare") == 0);
    assert!(hub(&["decizii"], "decizii") == 0);
    assert!(hub(&["stare", "../x"], "proiect cu ..") == 1);
    info!("test: hub citit din OS OK");
    // P6-475 (C-198 4.6): the hub from the OS — every project's state, ACUM.md, "În vigoare acum", a note written from the OS.
    assert!(hub(&["stari"], "stari") == 0);
    assert!(hub(&["acum"], "acum") == 0);
    let old_decisions: alloc::string::String = (1..=50).map(|i| alloc::format!("- decizia {}\n", i)).collect();
    let mut decisions = alloc::string::String::from("# Decizii\n\n## \u{ce}n vigoare acum\n- regula 1 in vigoare\n- regula 2 in vigoare\n\n## Decizii noi\n");
    for i in 1..=20 {
        decisions += &alloc::format!("- noua {}\n", i);
    }
    put("/etc/decizii-noi.md", decisions.as_bytes());
    assert!(run(good, &["/etc/decizii-noi.md", R, "DECIZII.md"], "decizii cu in vigoare") == 0);
    assert!(hub(&["decizii"], "decizii in vigoare") == 0);
    put("/etc/decizii-noi.md", old_decisions.as_bytes());
    assert!(run(good, &["/etc/decizii-noi.md", R, "DECIZII.md"], "decizii inapoi") == 0);
    assert!(hub(&["note"], "note fara note") == 0);
    assert!(run(good, &["--nota"], "nota fara text") == 1);
    assert!(run(good, &["--nota", "proba 4.6:", "nota", "din", "OS"], "nota") == 0);
    assert!(run(None, &["--nota", "alta"], "nota fara token") == 1);
    let _ = fs::remove("/etc/github.token");
    put("/etc/github.token", b"tok-gh\n");
    assert!(hub(&["note"], "note") == 0);
    assert!(hub(&["nota", "x"], "nota prin gh-ia") == 1);
    info!("test: hub din OS (4.6): stari, acum, in vigoare acum, nota scrisa din OS OK");
    // P6-64 (C-87 item 2): Adrian's commands from the hub file `integrare/cyber-universe/os-comenzi.md`, only the
    // allow-listed ones, each once; the report goes to the hub.
    shell::hubcmd::self_test();
    let _ = fs::remove("/etc/hub/facute.txt");
    shell::hubcmd::command(&["--arata"]);
    assert!(fs::kind("/etc/hub/facute.txt").is_err(), "test: --arata nu noteaza nimic");
    shell::hubcmd::command(&[]);
    let ran = alloc::string::String::from_utf8(fs::read_all("/etc/hub/facute.txt").unwrap_or_default()).unwrap_or_default();
    let ids: alloc::vec::Vec<&str> = ran.lines().filter_map(|l| l.split_whitespace().next()).collect();
    assert!(ids == ["K-1", "K-2", "K-4"], "test: facute.txt: {:?}", ran);
    assert!(ran.lines().nth(1).is_some_and(|l| l.ends_with(" refuzat")), "test: K-2 trebuia refuzat: {:?}", ran);
    let l = ledger();
    let dest = l.lines().find(|x| x.starts_with("hub-")).and_then(|x| x.split(" -> ").nth(1)).expect("test: raportul hub- in trimise.txt");
    assert!(take(&[R, dest, "/etc/hub-inapoi.txt"], "raport comenzi hub") == 0);
    let back = alloc::string::String::from_utf8(fs::read_all("/etc/hub-inapoi.txt").unwrap_or_default()).unwrap_or_default();
    assert!(back.contains("== [1/3] K-1: uptime ==") && back.contains("REFUZAT: gpu lant scrie in placa video") && back.contains("REZULTAT: 2 rulate, 1 refuzate"), "test: raportul hub: {}", back);
    assert!(back.contains("memorie:") || back.contains("libera"), "test: raportul hub nu are iesirea lui `mem`: {}", back);
    shell::hubcmd::command(&[]); // the same file again: every ID already ran
    assert!(fs::read_all("/etc/hub/facute.txt").map(|t| t.len()).unwrap_or(0) == ran.len(), "test: a doua rulare a notat ceva");
    info!("test: comenzile din hub rulate in OS OK");
    // C-104 (P6-73): `hub asculta` = the same in a loop; two commands arrive in the hub at different rounds, each runs
    // once, and each answer is its own file in the hub (`integrare/cyber-universe/raspunsuri/K-<nr>.txt`).
    let base = "# Comenzi pentru OS\n\n- [ ] K-1: uptime\n- [ ] K-2: `gpu lant`\n- [x] K-3: hw\n- [ ] K-4: mem\n- [ ] K-5: uptime\n";
    shell::hubcmd::listen_test(|round| {
        let text = if round < 3 { alloc::string::String::from(base) } else { alloc::format!("{}- [ ] K-6: mem\n", base) };
        put("/etc/os-comenzi-nou.md", text.as_bytes());
        assert!(run(good, &["/etc/os-comenzi-nou.md", R, shell::hubcmd::HUB_FILE], "comanda noua in hub") == 0);
    });
    let ran2 = alloc::string::String::from_utf8(fs::read_all("/etc/hub/facute.txt").unwrap_or_default()).unwrap_or_default();
    let ids2: alloc::vec::Vec<&str> = ran2.lines().filter_map(|l| l.split_whitespace().next()).collect();
    assert!(ids2 == ["K-1", "K-2", "K-4", "K-5", "K-6"], "test: hub asculta: facute.txt: {:?}", ran2);
    let answer = |id: &str| {
        let local = alloc::format!("/etc/raspuns-{}.txt", id);
        let remote = alloc::format!("integrare/cyber-universe/raspunsuri/{}.txt", id);
        assert!(take(&[R, &remote, &local], "raspuns din hub") == 0, "test: {} lipseste din hub", remote);
        alloc::string::String::from_utf8(fs::read_all(&local).unwrap_or_default()).unwrap_or_default()
    };
    let a5 = answer("K-5");
    assert!(a5.contains("== raspuns Cyber Universe OS: K-5 ==") && a5.contains("comanda: uptime") && a5.contains("-- gata in "), "test: K-5: {}", a5);
    let a6 = answer("K-6");
    assert!(a6.contains("comanda: mem") && (a6.contains("memorie") || a6.contains("libera")), "test: K-6: {}", a6);
    let a2 = answer("K-2");
    assert!(a2.contains("REFUZAT: gpu lant scrie in placa video") && a2.contains("-- nerulat"), "test: K-2: {}", a2);
    assert!(run(good, &["--raspuns", "/etc/raspuns-K-5.txt", "K-../x"], "raspuns cu ID gresit") == 1);
    info!("test: hub asculta OK");
    // C-105 (P6-75): `ciclu-test os-<N>` is refused without both of Adrian's keys (the file on the stick, the decision in
    // DECIZII.md) and for a bad form; with both keys, an update that fails stops the cycle with nothing changed.
    shell::ciclu::self_test();
    shell::antrenare::self_test();
    // P6-151: the checkpoint format (round trip, a flipped bit, a cut file).
    shell::punct_control::self_test();
    // P6-108 (C-159 step 1): the live channel's gate (signature, number, once only, board without the key) and echo.
    shell::live::self_test();
    let mut cmds = alloc::format!("{}- [ ] K-6: mem\n- [ ] K-7: ciclu-test os-42\n", base);
    let push_cmds = |text: &str| {
        put("/etc/os-comenzi-nou.md", text.as_bytes());
        assert!(run(good, &["/etc/os-comenzi-nou.md", R, shell::hubcmd::HUB_FILE], "comanda noua in hub") == 0);
    };
    let _ = fs::remove("/etc/hub/permite-test-placa");
    push_cmds(&cmds);
    shell::hubcmd::command(&[]);
    let a7 = answer("K-7");
    assert!(a7.contains("REFUZAT: ciclul de test e DEZACTIVAT: lipseste /etc/hub/permite-test-placa") && a7.contains("-- nerulat"), "test: K-7: {}", a7);
    put("/etc/hub/permite-test-placa", b"");
    cmds.push_str("- [ ] K-8: ciclu-test os-42\n- [ ] K-9: ciclu-test 42\n");
    push_cmds(&cmds);
    shell::hubcmd::command(&[]);
    let a8 = answer("K-8");
    assert!(a8.contains("REFUZAT: ciclul de test e DEZACTIVAT: in DECIZII.md din hub nu e nicio decizie cu `ciclu-test activat`"), "test: K-8: {}", a8);
    assert!(answer("K-9").contains("REFUZAT: forma corecta: `ciclu-test os-<numar>`"), "test: K-9");
    put("/etc/decizii-nou.md", b"# Decizii\n- 2026-11-30 \xe2\x80\x94 ciclu-test activat (proba din QEMU)\n");
    assert!(run(good, &["/etc/decizii-nou.md", R, "DECIZII.md"], "decizia de proba in hub") == 0);
    put("/etc/update.conf", b"dir = /etc/stick-lipsa\ntoken = /etc/github.token\n");
    cmds.push_str("- [ ] K-10: ciclu-test os-42\n");
    push_cmds(&cmds);
    shell::hubcmd::command(&[]);
    let a10 = answer("K-10");
    assert!(
        a10.contains("== ciclu-test os-42 ==") && a10.contains("actualizeaza --versiune os-42 (codul 1)") && a10.contains("nu e marcat pentru scriere")
            && a10.contains("CICLU OPRIT la actualizare") && a10.contains("-- gata in "),
        "test: K-10: {}",
        a10
    );
    assert!(!shell::ciclu::in_progress(), "test: ciclu.txt a ramas dupa un ciclu oprit");
    // P6-351 step 3: the OS's test queue in the hub (both keys on, the stick not marked for writing: every update stops
    // before anything changes). Without the switch nothing is read or written; with it: a wrong row noted, Q-2 and Q-3
    // started (PORNIT) and stopped at the update (ESUAT), then 2 failures in a row -> `coada: OPRITA` once; Q-4 never starts.
    let t = "test-placa --tablou-viteza";
    put("/etc/coada-nou.md", alloc::format!("# Coada OS\n- Q-1 \u{b7} os-x \u{b7} {t}\n- Q-2 \u{b7} os-42 \u{b7} {t}\n- Q-3 \u{b7} cand-43a \u{b7} {t}\n- Q-4 \u{b7} os-44 \u{b7} {t}\n").as_bytes());
    assert!(run(good, &["/etc/coada-nou.md", R, "placa/coada-os.md"], "coada OS in hub") == 0);
    let _ = fs::remove("/etc/hub/coada-pornita");
    shell::coada::round();
    assert!(take(&[R, shell::coada::STATE_HUB, "/etc/coada-stare.txt"], "starea cozii (fara comutator)") != 0, "test: coada: fara comutator s-a scris starea");
    put("/etc/hub/coada-pornita", b"");
    for _ in 0..4 {
        shell::coada::round();
    }
    assert!(take(&[R, shell::coada::STATE_HUB, "/etc/coada-stare.txt"], "starea cozii") == 0, "test: coada: starea lipseste din hub");
    let st = alloc::string::String::from_utf8(fs::read_all("/etc/coada-stare.txt").unwrap_or_default()).unwrap_or_default();
    let mut at = 0;
    for want in ["Q-1 \u{b7} ESUAT", "rand gresit", "Q-2 \u{b7} PORNIT", "os-42", "Q-2 \u{b7} ESUAT", "CICLU OPRIT la actualizare", "Q-3 \u{b7} PORNIT", "cand-43a", "Q-3 \u{b7} ESUAT", "coada: OPRITA (2 esecuri la rand"] {
        let Some(k) = st[at..].find(want) else { panic!("test: coada: lipseste `{}` (dupa octetul {}) in:\n{}", want, at, st) };
        at += k + want.len();
    }
    assert!(st.matches("coada: OPRITA").count() == 1 && !st.contains("Q-4"), "test: coada: {}", st);
    assert!(!shell::ciclu::in_progress(), "test: coada: ciclu.txt a ramas dupa un ciclu oprit");
    let _ = fs::remove("/etc/hub/coada-pornita");
    info!("test: coada OS (P6-351 pasul 3): fara comutator nimic; rand gresit, 2 cicluri oprite la actualizare, coada OPRITA o data OK");
    // P6-351 step 4: a queue cycle found at boot 3 h after it began (limit 60 min from coada.conf) is not tested: ESUAT
    // (timp depasit) in the hub's state file, ciclu.txt gone, nothing written in the card (no stick here: no old version).
    let now = shell::ciclu::rtc_secs().expect("test: ceasul RTC");
    put("/etc/hub/coada.conf", b"timp_maxim_min=60\n");
    put("/etc/hub/ciclu.txt", alloc::format!("faza=test-pornit\ncomanda=Q-9\nversiune=os-42\ni9=c135\nrand={t}\ninceput={}\n", now - 3 * 3600).as_bytes());
    shell::ciclu::resume();
    assert!(!shell::ciclu::in_progress(), "test: coada: ciclu.txt a ramas dupa timpul depasit");
    assert!(take(&[R, shell::coada::STATE_HUB, "/etc/coada-stare.txt"], "starea cozii (timp)") == 0);
    let st = alloc::string::String::from_utf8(fs::read_all("/etc/coada-stare.txt").unwrap_or_default()).unwrap_or_default();
    assert!(st.contains("Q-9 \u{b7} ESUAT") && st.contains("timp depasit (180 min de la inceput, maxim 60 min)"), "test: coada: timp depasit: {}", st);
    let _ = fs::remove("/etc/hub/coada.conf");
    info!("test: coada OS (P6-351 pasul 4): ciclul gasit la pornire dupa 3 h (maxim 60 min) = ESUAT timp depasit, fara test OK");
    // P6-453 (PLAN-OS 3.1): a queue row that is a line of the automatic list (`uptime`, reads only), found at boot after
    // its version was put in place: run as the list runs it, no board test, GATA with its output in the hub's state.
    put("/etc/hub/ciclu.txt", alloc::format!("faza=test\ncomanda=Q-10\nversiune=os-42\ni9=c135\nrand=uptime\ninceput={}\n", now).as_bytes());
    let runs = shell::ciclu::board_runs();
    shell::ciclu::resume();
    assert!(!shell::ciclu::in_progress(), "test: coada: ciclu.txt a ramas dupa randul listei");
    assert!(shell::ciclu::board_runs() == runs, "test: coada: randul listei a pornit un test pe placa");
    assert!(take(&[R, shell::coada::STATE_HUB, "/etc/coada-stare.txt"], "starea cozii (randul listei)") == 0);
    let st = alloc::string::String::from_utf8(fs::read_all("/etc/coada-stare.txt").unwrap_or_default()).unwrap_or_default();
    assert!(st.contains("Q-10 \u{b7} GATA") && st.contains("randul listei `uptime` rulat pana la capat"), "test: coada: randul listei: {}", st);
    info!("test: coada OS (P6-453): randul listei automate (uptime) rulat fara placa, GATA in starea cozii OK");
    // P6-549 (C-203): a whole list as one row. (1) Found at boot after its version was put in place: run by the automatic
    // list's own code, no restart, GATA with its result; the cycle's report has the list's. (2) A refused line = ESUAT.
    {
        use shell::coada_lista as cl;
        let state_now = || {
            assert!(take(&[R, shell::coada::STATE_HUB, "/etc/coada-stare.txt"], "starea cozii (lista)") == 0);
            alloc::string::String::from_utf8(fs::read_all("/etc/coada-stare.txt").unwrap_or_default()).unwrap_or_default()
        };
        let cycle = |id: u32, lines: &[&str]| {
            let row = cl::store(&cl::check(id, lines).expect("test: lista")).expect("test: lista pe stick");
            put("/etc/hub/ciclu.txt", alloc::format!("faza=test\ncomanda=Q-{id}\nversiune=os-42\ni9=c135\nrand={row}\ninceput={now}\n").as_bytes());
            shell::ciclu::resume();
            assert!(!shell::ciclu::in_progress() && fs::kind("/etc/auto/teste.txt").is_err() && fs::kind("/etc/auto/in-lucru.txt").is_err(), "test: coada lista: urme ramase");
            assert!(!shell::auto::unattended(), "test: coada lista: ceasul de siguranta a ramas pornit");
        };
        cycle(20, &["  ceas 60", "  ore-max 1", "  reia 1", "  uptime", "  mem"]);
        let st = state_now();
        assert!(st.contains("Q-20 \u{b7} GATA") && st.contains("REZULTAT: 2 rulate, 0 refuzate"), "test: coada lista: {}", st);
        cycle(21, &["  uptime", "  run kronos --model ultimul-513 --examen /etc/x.txt"]);
        let st = state_now();
        assert!(st.contains("Q-21 \u{b7} ESUAT") && st.contains("1 rulate, 1 refuzate"), "test: coada lista: {}", st);
        let mut reports: alloc::vec::Vec<_> = fs::list("/etc/raport").unwrap_or_default().into_iter().map(|(n, _)| n).filter(|n| n.starts_with("ciclu-")).collect();
        reports.sort();
        let texts: alloc::vec::Vec<_> = reports.iter().map(|n| alloc::string::String::from_utf8_lossy(&fs::read_all(&alloc::format!("/etc/raport/{n}")).unwrap_or_default()).into_owned()).collect();
        assert!(texts.iter().any(|t| t.contains("comanda: Q-20") && t.contains("== [2/2] mem ==") && t.contains("CICLU GATA (os-42)")), "test: coada lista: raportul ciclului nu are raportul listei");
        assert!(texts.iter().any(|t| t.contains("comanda: Q-21") && t.contains("REFUZAT: ultimul-513: ")), "test: coada lista: ultimul-513 fara model trebuia refuzat");
        // (3) A list cut off by a restart: the boot finds it, the next round writes its end; (4) one stopped by the
        // emergency stop: ESUAT and the queue stopped, the row after it never starts; (5) a wrong list is never started.
        let queue_is = |rows: &str, state: &str| {
            put("/etc/coada-nou.md", rows.as_bytes());
            assert!(run(good, &["/etc/coada-nou.md", R, "placa/coada-os.md"], "coada OS in hub (lista)") == 0);
            put("/etc/coada-stare-noua.md", state.as_bytes());
            assert!(run(good, &["/etc/coada-stare-noua.md", R, shell::coada::STATE_HUB], "starea cozii pusa de test") == 0);
        };
        let on_stick = |id: u32| {
            let text = cl::check(id, &["uptime", "mem"]).expect("test: lista");
            let word = cl::store(&text).expect("test: lista");
            let sha = alloc::string::String::from(cl::stored_word(&word).expect("test: suma listei"));
            put("/etc/hub/coada-lista-stare.txt", alloc::format!("comanda=Q-{id}\nversiune=os-42\nlista={sha}\n").as_bytes());
            put("/etc/auto/teste.txt", text.as_bytes());
            sha
        };
        put("/etc/hub/coada-pornita", b"");
        let sha = on_stick(22);
        put("/etc/auto/raport-taiat.txt", b"in lucru: uptime\n");
        put("/etc/auto/in-lucru.txt", alloc::format!("/etc/auto/raport-taiat.txt\nlista sha256 {sha}\n").as_bytes());
        shell::auto::run_if_present();
        queue_is("- Q-22 \u{b7} os-42 \u{b7} lista\n  uptime\n  mem\n", "# Starea\nQ-22 \u{b7} PORNIT 01:00 \u{b7} os-42\n");
        shell::coada::round();
        let st = state_now();
        assert!(st.contains("Q-22 \u{b7} ESUAT") && st.contains("lista taiata") && !st.contains("OPRITA"), "test: coada lista taiata: {}", st);
        on_stick(23);
        shell::auto::close_for_emergency("oprit de urgenta (proba)");
        queue_is(
            "- Q-23 \u{b7} os-42 \u{b7} lista\n  uptime\n  mem\n- Q-24 \u{b7} os-42 \u{b7} lista\n  uptime\n",
            "# Starea\nQ-23 \u{b7} PORNIT 01:00 \u{b7} os-42\n",
        );
        shell::coada::round();
        shell::coada::round();
        let st = state_now();
        assert!(st.contains("Q-23 \u{b7} ESUAT") && st.contains("coada: OPRITA (oprire de urgenta la Q-23") && !st.contains("Q-24"), "test: coada oprita de urgenta: {}", st);
        // (6) No board test left in this power-on: the row waits (said once), it is not a failure.
        while shell::ciclu::board_slot().is_ok() {}
        queue_is(
            "- Q-25 \u{b7} os-42 \u{b7} lista\n  uptime\n  rm -r /\n- Q-26 \u{b7} os-42 \u{b7} lista\n  test-placa\n",
            "# Starea\n",
        );
        shell::coada::round();
        shell::coada::round();
        let st = state_now();
        assert!(st.contains("Q-25 \u{b7} ESUAT") && st.contains("rand gresit") && !st.contains("Q-25 \u{b7} PORNIT"), "test: coada lista gresita: {}", st);
        assert!(st.matches("Q-26 \u{b7} ASTEAPTA").count() == 1 && !st.contains("Q-26 \u{b7} PORNIT"), "test: coada fara locuri pe placa: {}", st);
        // P6-550: the `actualizare` row: waits (once) without the signing key, then without the restart key; with both it
        // starts, only signed, and the update stops here (the stick is not marked). Found at boot, even 3 h late, it says how
        // the update ended (here no release on the stick), runs nothing and never goes back to the old version.
        let update = |id: u32| alloc::format!("- Q-{id} \u{b7} os-42 \u{b7} actualizare\n");
        // P6-573: a real build carries the project's key in the initrd; the test takes it away and puts it back at the end.
        let real_key = fs::read_all("/etc/cheie-actualizari.pub").ok();
        let _ = fs::remove("/etc/cheie-actualizari.pub");
        queue_is(&update(27), "# Starea\n");
        shell::coada::round();
        shell::coada::round();
        let st = state_now();
        assert!(st.matches("Q-27 \u{b7} ASTEAPTA").count() == 1 && st.contains("nu are cheia de semnare") && !st.contains("PORNIT"), "test: coada actualizare fara cheie: {}", st);
        put("/etc/cheie-actualizari.pub", b"04\n");
        queue_is(&update(28), "# Starea\n");
        shell::coada::round();
        let st = state_now();
        assert!(st.contains("Q-28 \u{b7} ASTEAPTA") && st.contains("coada-reporneste") && !st.contains("PORNIT"), "test: coada actualizare fara repornire: {}", st);
        put("/etc/hub/coada-reporneste", b"");
        shell::coada::round();
        let st = state_now();
        assert!(st.contains("Q-28 \u{b7} PORNIT") && st.contains("Q-28 \u{b7} ESUAT") && st.contains("CICLU OPRIT la actualizare"), "test: coada actualizare: {}", st);
        put("/etc/hub/ciclu.txt", alloc::format!("faza=test\ncomanda=Q-29\nversiune=os-42\ni9=c135\nrand=actualizare\ninceput={}\n", now - 3 * 3600).as_bytes());
        shell::ciclu::resume();
        let st = state_now();
        assert!(!shell::ciclu::in_progress() && st.contains("Q-29 \u{b7} ESUAT") && st.contains("pe stick nu e os-42") && !st.contains("timp depasit"), "test: capatul actualizarii: {}", st);
        let _ = fs::remove("/etc/cheie-actualizari.pub");
        if let Some(k) = real_key {
            put("/etc/cheie-actualizari.pub", &k);
        }
        let _ = fs::remove("/etc/hub/coada-reporneste");
        info!("test: coada OS (P6-550): randul actualizare asteapta cheia si repornirea, porneste doar semnat, capatul dupa repornire OK");
        let _ = fs::remove("/etc/hub/coada-pornita");
        info!("test: coada OS (P6-549): lista intreaga GATA / refuzata, taiata, oprita de urgenta, asteptarea unei reporniri OK");
    }
    let _ = fs::remove("/etc/update.conf");
    let _ = fs::remove("/etc/hub/permite-test-placa");
    info!("test: ciclu-test: refuzat fara cheile lui Adrian, oprit curat la actualizare OK");
    // P6-61 step 4 (F8): commits on a branch `os/...` (made from main), never on main; folders listed.
    let push = |args: &[&str], what: &str| {
        let mut all = alloc::vec!["gh-trimite"];
        all.extend_from_slice(args);
        let id = proc::spawn_path("/bin/gh-trimite", &all).expect("test: /bin/gh-trimite");
        let code = proc::wait_child(id);
        info!("test: gh-trimite ({}) a iesit cu codul {}", what, code);
        code
    };
    assert!(push(&["--ramura", "main", "/etc/nota.txt", R, "note/x.txt"], "ramura main") == 1);
    assert!(push(&["--ramura", "os/../main", "/etc/nota.txt", R, "note/x.txt"], "ramura cu ..") == 1);
    assert!(push(&["--ramura", "os/test-f8", "/etc/nota.txt", R, "note/pe-ramura.txt"], "ramura noua") == 0);
    assert!(push(&["/etc/mare-inapoi.bin", R, "date/b.bin", "--ramura", "os/test-f8"], "ramura existenta") == 0);
    assert!(take(&[R, "note/pe-ramura.txt", "/etc/y.txt"], "main neatins") == 1);
    let list = |args: &[&str], what: &str| {
        let mut all = alloc::vec!["gh-ia", "--lista"];
        all.extend_from_slice(args);
        let id = proc::spawn_path("/bin/gh-ia", &all).expect("test: /bin/gh-ia");
        let code = proc::wait_child(id);
        info!("test: gh-ia --lista ({}) a iesit cu codul {}", what, code);
        code
    };
    assert!(list(&[R, "note"], "main") == 0);
    assert!(list(&[R, "note", "--ramura", "os/test-f8"], "ramura") == 0);
    assert!(list(&[R, "nu-exista"], "dosar lipsa") == 1);
    info!("test: git simplu pe ramuri os/ OK");
    // P6-109 (C-159 step 1): a whole live session against the test server (tools/ghpush-test-server.py plays the command
    // centre): no key = no session; with the key 9 command files, 5 refused (bad signature, wrong number, repeated,
    // board without the key, nested `live`), 4 run (`uptime`, `stare`, a missing program with its exit code, `gata`).
    let _ = fs::remove("/etc/hub/live.cheie");
    let e = shell::live::test_session(1).expect_err("test: live fara cheie a pornit");
    assert!(e.starts_with("cheia /etc/hub/live.cheie lipseste"), "test: live fara cheie: {}", e);
    info!("test: live: fara cheie nu porneste OK");
    put("/etc/hub/live.cheie", b"cheie-de-proba-a-canalului-viu-P6-109-qemu");
    shell::live::secret_test(); // P6-113
    let sum = shell::live::test_session(1).expect("test: sesiunea vie");
    assert!(sum.ran == 4 && sum.refused == 5 && sum.unsent == 0 && sum.end.starts_with("gata"), "test: live: {:?}", sum);
    let live_take = |name: &str| {
        let remote = alloc::format!("live/{}/{}", sum.session, name);
        let local = alloc::format!("/etc/live-{}", name);
        let id = proc::spawn_path("/bin/gh-ia", &["gh-ia", "--live-ia", &remote, &local]).expect("test: /bin/gh-ia");
        assert!(proc::wait_child(id) == 0, "test: live: {} lipseste din hub", remote);
        alloc::string::String::from_utf8(fs::read_all(&local).unwrap_or_default()).unwrap_or_default()
    };
    let want = [
        (1, "ok", ""),
        (2, "REFUZAT", "semnatura gresita"),
        (3, "REFUZAT", "numar gresit: astept nr 3"),
        (4, "REFUZAT", "comanda repetata: nr 1"),
        (5, "REFUZAT", "comanda scrie in placa video"),
        (6, "ok", ""),
        (7, "REFUZAT", "o sesiune vie nu porneste"),
        (8, "ok", ""),
        (9, "ok", ""),
    ];
    for (nr, state, why) in want {
        let c = live_take(&alloc::format!("c-{:04}.json", nr));
        let r = live_take(&alloc::format!("r-{:04}.json", nr));
        let v = cyber_json::parse(&r).unwrap_or_else(|_| panic!("test: live: r-{:04} nu e JSON: {}", nr, r));
        let field = |k: &str| v.get(k).and_then(cyber_json::Value::as_str).unwrap_or("");
        assert!(field("ecou") == c, "test: live: r-{:04}: ecoul difera", nr);
        assert!(field("stare") == state && field("motiv").starts_with(why), "test: live: r-{:04}: {}", nr, r);
        assert!(field("sesiune") == sum.session && field("forma") == "cyber-live-1", "test: live: r-{:04}: {}", nr, r);
        if state == "ok" {
            assert!(field("sistem").starts_with("cyber-universe ") && v.get("durata_ms").is_some(), "test: live: r-{:04}: {}", nr, r);
        }
    }
    let r1 = live_take("r-0001.json");
    let v1 = cyber_json::parse(&r1).expect("test: live: r-0001");
    assert!(v1.get("cod").and_then(cyber_json::Value::as_i64) == Some(0) && v1.get("iesire").and_then(cyber_json::Value::as_str).is_some_and(|t| !t.is_empty()), "test: live: uptime: {}", r1);
    let r6 = live_take("r-0006.json");
    assert!(cyber_json::parse(&r6).ok().and_then(|v| v.get("iesire").and_then(cyber_json::Value::as_str).map(|t| t.contains("memorie libera"))) == Some(true), "test: live: stare: {}", r6);
    let r8 = live_take("r-0008.json");
    assert!(cyber_json::parse(&r8).ok().and_then(|v| v.get("cod").and_then(cyber_json::Value::as_i64)) == Some(126), "test: live: cod: {}", r8);
    let jr = alloc::string::String::from_utf8(fs::read_all(&alloc::format!("/etc/hub/live/{}/jurnal.txt", sum.session)).unwrap_or_default()).unwrap_or_default();
    let lines: alloc::vec::Vec<&str> = jr.lines().filter(|l| !l.starts_with('#')).collect();
    assert!(lines.len() == 13 && lines[0].starts_with("1 incepe ") && lines[1].starts_with("1 gata ") && lines[2].starts_with("2 refuz "), "test: live: jurnalul: {}", jr);
    info!("test: live: sesiunea {} prin hub: 4 rulate, 5 refuzate, ecoul exact, jurnalul pe stick OK", sum.session);
    // P6-129 (C-159 step 3, part 1): the heartbeat — the last `puls.json` in the hub = the one on the stick, and it says
    // the session ended (`gata`), the number awaited next and what ran.
    let pl = live_take("puls.json");
    let pv = cyber_json::parse(&pl).unwrap_or_else(|_| panic!("test: live: puls.json nu e JSON: {}", pl));
    let pf = |k: &str| -> alloc::string::String { pv.get(k).and_then(cyber_json::Value::as_str).unwrap_or("").into() };
    let pi = |k: &str| pv.get(k).and_then(cyber_json::Value::as_i64).unwrap_or(-1);
    let on_stick = alloc::string::String::from_utf8(fs::read_all(&alloc::format!("/etc/hub/live/{}/puls.json", sum.session)).unwrap_or_default()).unwrap_or_default();
    assert!(pl == on_stick, "test: live: puls.json din hub difera de cel de pe stick");
    assert!(pf("stare").starts_with("incheiata: gata") && pf("sesiune") == sum.session && pi("astept_nr") == 10 && pi("rulate") == 4 && pi("refuzate") == 5 && pi("puls") >= 1, "test: live: puls: {}", pl);
    info!("test: live: puls.json in hub (pulsul {}, {}) OK", pi("puls"), pf("stare"));
    // P6-144 (C-158 point 9): the phone state — `telefon` twice (the second rewrites both files in the hub), then both
    // read back from `live/telefon/`: the summary = the one on the stick, the screen a PNG.
    let t0p = crate::time::uptime_ms().unwrap_or(0);
    let o1 = shell::live::phone();
    let o2 = shell::live::phone();
    assert!(o1.contains("stare.md") && o1.contains("trimis in hub") && o2.contains("trimis in hub") && !o2.contains("nu a plecat"), "test: telefon: {} / {}", o1, o2);
    let get = |name: &str| -> alloc::vec::Vec<u8> {
        let remote = alloc::format!("{}/{}", shell::live::PHONE_REMOTE, name);
        let local = alloc::format!("/etc/telefon-{}", name);
        let id = proc::spawn_path("/bin/gh-ia", &["gh-ia", "--live-ia", &remote, &local]).expect("test: /bin/gh-ia");
        assert!(proc::wait_child(id) == 0, "test: telefon: {} lipseste din hub", remote);
        fs::read_all(&local).unwrap_or_default()
    };
    let md = get("stare.md");
    let md_stick = fs::read_all("/etc/hub/telefon/stare.md").unwrap_or_default();
    let md_text = alloc::string::String::from_utf8_lossy(&md).into_owned();
    assert!(md == md_stick && md_text.contains("starea pe telefon") && md_text.contains("teste pe placa in aceasta pornire"), "test: telefon: stare.md: {}", md_text);
    let png = get("ecran.png");
    assert!(png.starts_with(b"\x89PNG") || md_text.contains("fara ecran"), "test: telefon: ecran.png nu e PNG ({} octeti)", png.len());
    info!("test: telefon: stare.md ({} octeti) si ecran.png ({} octeti) in hub, rescrise a doua oara OK in {} ms", md.len(), png.len(), crate::time::uptime_ms().unwrap_or(0).saturating_sub(t0p));
    // P6-118 (C-161 point 1): a second session with `permite-live-placa` (and without `permite-test-placa`): `gpu lant`
    // gets its DA question answered at once (never DA), `test-placa` with a wrong form and without Adrian's key is
    // `REFUZAT` in `iesire` (code 1, nothing on the board), a second correct `test-placa` is refused by the gate.
    let _ = fs::remove("/etc/hub/permite-test-placa");
    put("/etc/hub/permite-live-placa", b"proba");
    let t0 = crate::time::uptime_ms().unwrap_or(0);
    let sum2 = shell::live::test_session(1).expect("test: sesiunea vie a doua");
    let _ = fs::remove("/etc/hub/permite-live-placa");
    // P6-143: the second correct `test-placa` is no longer refused by the session (the power-on's limit holds).
    assert!(sum2.ran == 5 && sum2.refused == 0 && sum2.end.starts_with("gata"), "test: live placa: {:?}", sum2);
    let take2 = |name: &str| {
        let remote = alloc::format!("live/{}/{}", sum2.session, name);
        let local = alloc::format!("/etc/live2-{}", name);
        let id = proc::spawn_path("/bin/gh-ia", &["gh-ia", "--live-ia", &remote, &local]).expect("test: /bin/gh-ia");
        assert!(proc::wait_child(id) == 0, "test: live placa: {} lipseste din hub", remote);
        let r = alloc::string::String::from_utf8(fs::read_all(&local).unwrap_or_default()).unwrap_or_default();
        cyber_json::parse(&r).unwrap_or_else(|_| panic!("test: live placa: {} nu e JSON: {}", name, r))
    };
    let s = |v: &cyber_json::Value, k: &str| alloc::string::String::from(v.get(k).and_then(cyber_json::Value::as_str).unwrap_or(""));
    let r1 = take2("r-0001.json");
    let o1 = s(&r1, "iesire");
    assert!(s(&r1, "stare") == "ok" && o1.contains("cere DA de la tastatura: doar cu Adrian de fata") && o1.contains("gpu lant: oprit, nimic scris in placa"), "test: live placa: gpu lant: {}", o1);
    let r2 = take2("r-0002.json");
    assert!(s(&r2, "stare") == "ok" && r2.get("cod").and_then(cyber_json::Value::as_i64) == Some(1) && s(&r2, "iesire").starts_with("REFUZAT: forma corecta"), "test: live placa: forma: {:?}", s(&r2, "iesire"));
    let r3 = take2("r-0003.json");
    let o3 = s(&r3, "iesire");
    assert!(s(&r3, "stare") == "ok" && r3.get("cod").and_then(cyber_json::Value::as_i64) == Some(1) && o3.starts_with("REFUZAT: ciclul de test e DEZACTIVAT") && o3.contains("permite-test-placa"), "test: live placa: cheia: {}", o3);
    let r4 = take2("r-0004.json");
    let o4 = s(&r4, "iesire");
    assert!(s(&r4, "stare") == "ok" && r4.get("cod").and_then(cyber_json::Value::as_i64) == Some(1) && o4.starts_with("REFUZAT: ciclul de test e DEZACTIVAT"), "test: live placa: a doua: {}", o4);
    let ms = crate::time::uptime_ms().unwrap_or(0).saturating_sub(t0);
    info!("test: live: comanda de placa a modului viu (DA raspuns pe loc, forma, cheia, a doua comanda ajunge la chei) OK in {} ms", ms);
    // P6-111 (C-159 step 2, part 1): the live terminal — `ecran` shows its prompt, `scrie uptime` + `tasta enter` runs
    // the command in the terminal's own shell, a typed board command is refused by that shell (never by keys), `alt+tab`
    // is refused at the gate, `ecran` at the end shows all of it.
    let sum3 = shell::live::test_session(1).expect("test: sesiunea vie a treia");
    assert!(sum3.ran == 8 && sum3.refused == 1 && sum3.end.starts_with("gata"), "test: live terminal: {:?}", sum3);
    let take3 = |name: &str| {
        let remote = alloc::format!("live/{}/{}", sum3.session, name);
        let local = alloc::format!("/etc/live3-{}", name);
        let id = proc::spawn_path("/bin/gh-ia", &["gh-ia", "--live-ia", &remote, &local]).expect("test: /bin/gh-ia");
        assert!(proc::wait_child(id) == 0, "test: live terminal: {} lipseste din hub", remote);
        let r = alloc::string::String::from_utf8(fs::read_all(&local).unwrap_or_default()).unwrap_or_default();
        cyber_json::parse(&r).unwrap_or_else(|_| panic!("test: live terminal: {} nu e JSON: {}", name, r))
    };
    let r1 = take3("r-0001.json");
    assert!(s(&r1, "stare") == "ok" && s(&r1, "iesire").contains("cyber> "), "test: live terminal: ecran: {:?}", s(&r1, "iesire"));
    let r2 = take3("r-0002.json");
    assert!(s(&r2, "iesire").contains("uptime"), "test: live terminal: scrie: {:?}", s(&r2, "iesire"));
    let r3 = take3("r-0003.json");
    assert!(s(&r3, "iesire").contains("pornit de "), "test: live terminal: enter: {:?}", s(&r3, "iesire"));
    let r4 = take3("r-0004.json");
    assert!(s(&r4, "iesire").contains("REFUZAT: prin taste nu ruleaza nimic ce scrie in placa video"), "test: live terminal: placa: {:?}", s(&r4, "iesire"));
    let r5 = take3("r-0005.json");
    assert!(s(&r5, "stare") == "REFUZAT" && s(&r5, "motiv").contains("alt+"), "test: live terminal: alt+tab: {:?}", s(&r5, "motiv"));
    let r6 = take3("r-0006.json");
    assert!(s(&r6, "stare") == "ok", "test: live terminal: taste: {:?}", r6);
    let r7 = take3("r-0007.json");
    let e7 = s(&r7, "iesire");
    let (term7, real7) = e7.split_once(shell::live::SCREEN_HEAD).unwrap_or(("", ""));
    assert!(term7.starts_with(shell::live::TERMINAL_HEAD) && term7.contains("cyber> uptime") && term7.contains("pornit de ") && term7.contains("REFUZAT: prin taste"), "test: live terminal: ecranul: {:?}", e7);
    // The real screen (the console, where the session was started): the lines the live loop printed, not the terminal's.
    assert!(real7.contains("live: c-0006 tasta: ctrl+c esc sus") && !real7.contains("cyber> uptime") && s(&r7, "ecran").contains("live: c-0007 ecran"), "test: live terminal: ecranul adevarat: {:?} / {:?}", real7, s(&r7, "ecran"));
    info!("test: live: terminalul viu (ecran, scrie + tasta enter, placa refuzata prin taste, alt+tab refuzat) OK");
    // P6-127: `captura` = a valid gray PNG of the screen, in the hub next to the answers.
    let r8 = take3("r-0008.json");
    let e8 = s(&r8, "iesire");
    assert!(r8.get("cod").and_then(cyber_json::Value::as_i64) == Some(0) && e8.starts_with("captura: captura-0008.png ("), "test: live captura: {:?}", e8);
    let id = proc::spawn_path("/bin/gh-ia", &["gh-ia", "--live-ia", &alloc::format!("live/{}/captura-0008.png", sum3.session), "/etc/live3-captura.png"]).expect("test: /bin/gh-ia");
    assert!(proc::wait_child(id) == 0, "test: live captura: lipseste din hub");
    let png = fs::read_all("/etc/live3-captura.png").unwrap_or_default();
    let local = fs::read_all(&alloc::format!("/etc/hub/live/{}/captura-0008.png", sum3.session)).unwrap_or_default();
    let (w, h) = (u32::from_be_bytes(png[16..20].try_into().unwrap()), u32::from_be_bytes(png[20..24].try_into().unwrap()));
    assert!(png.starts_with(b"\x89PNG\r\n\x1a\n") && png == local && w > 0 && h > 0 && png[24..26] == [8, 0], "test: live captura: PNG gresit ({} octeti)", png.len());
    assert!(gfx::png::crc32(&[&png[12..29]]) == u32::from_be_bytes(png[29..33].try_into().unwrap()), "test: live captura: CRC IHDR");
    info!("test: live: captura ecranului {} x {} ({} octeti, PNG gri) in hub OK", w, h, png.len());
    // P6-127: the desktop started from the live terminal; `muta` / `clic` move and press the cursor (the window server's
    // own position), Esc through the channel closes the desktop, a move without the desktop is code 1.
    let sum4 = shell::live::test_session(1).expect("test: sesiunea vie a patra");
    assert!(sum4.ran == 7 && sum4.refused == 0 && sum4.end.starts_with("gata") && !ui::running(), "test: live mouse: {:?}", sum4);
    let take4 = |name: &str| {
        let remote = alloc::format!("live/{}/{}", sum4.session, name);
        let local = alloc::format!("/etc/live4-{}", name);
        let id = proc::spawn_path("/bin/gh-ia", &["gh-ia", "--live-ia", &remote, &local]).expect("test: /bin/gh-ia");
        assert!(proc::wait_child(id) == 0, "test: live mouse: {} lipseste din hub", remote);
        let r = alloc::string::String::from_utf8(fs::read_all(&local).unwrap_or_default()).unwrap_or_default();
        cyber_json::parse(&r).unwrap_or_else(|_| panic!("test: live mouse: {} nu e JSON: {}", name, r))
    };
    let code = |v: &cyber_json::Value| v.get("cod").and_then(cyber_json::Value::as_i64);
    for (nr, want) in [(2, "mouse: cursorul la 100 80\n"), (3, "mouse: cursorul la 100 80; clic stanga\n"), (4, "mouse: cursorul la 200 150; clic dreapta\n")] {
        let r = take4(&alloc::format!("r-{:04}.json", nr));
        assert!(code(&r) == Some(0) && s(&r, "iesire") == want, "test: live mouse: r-{:04}: {:?}", nr, s(&r, "iesire"));
    }
    let r5 = take4("r-0005.json");
    assert!(code(&r5) == Some(0) && s(&r5, "iesire").starts_with("1 taste trimise desktopului"), "test: live mouse: esc: {:?}", s(&r5, "iesire"));
    let r6 = take4("r-0006.json");
    assert!(code(&r6) == Some(1) && s(&r6, "iesire").starts_with("mouse: desktopul nu ruleaza"), "test: live mouse: fara desktop: {:?}", s(&r6, "iesire"));
    info!("test: live: mouse-ul prin canal (desktop pornit din terminalul viu, muta, clic stanga/dreapta, Esc il inchide) OK");
    // P6-130 (C-159 step 3): `actualizeaza` through the channel (played: no release server here), the session ends asking
    // for the restart with the marker on the stick; the resume (as at boot) takes the same session from nr 3 to `gata`.
    shell::live::FAKE_UPDATE.store(true, core::sync::atomic::Ordering::Release);
    let sum5 = shell::live::test_session(1).expect("test: sesiunea vie a cincea");
    shell::live::FAKE_UPDATE.store(false, core::sync::atomic::Ordering::Release);
    assert!(sum5.ran == 1 && sum5.refused == 1 && sum5.restart.as_deref() == Some("os-999") && sum5.end.starts_with("repornire in os-999"), "test: live actualizeaza: {:?}", sum5);
    let marker = fs::read_all("/etc/hub/live/reluare.txt").expect("test: live actualizeaza: reluare.txt lipseste");
    let want = shell::live::Resume { session: sum5.session.clone(), minutes: 1, from_list: true, tag: alloc::string::String::from("os-999"), nr: 2 };
    assert!(shell::live::Resume::parse(&alloc::string::String::from_utf8_lossy(&marker)) == Some(want), "test: live actualizeaza: reluare.txt: {:?}", marker);
    let take5 = |name: &str| {
        let remote = alloc::format!("live/{}/{}", sum5.session, name);
        let local = alloc::format!("/etc/live5-{}", name);
        let id = proc::spawn_path("/bin/gh-ia", &["gh-ia", "--live-ia", &remote, &local]).expect("test: /bin/gh-ia");
        assert!(proc::wait_child(id) == 0, "test: live reluare: {} lipseste din hub", remote);
        let r = alloc::string::String::from_utf8(fs::read_all(&local).unwrap_or_default()).unwrap_or_default();
        cyber_json::parse(&r).unwrap_or_else(|_| panic!("test: live reluare: {} nu e JSON: {}", name, r))
    };
    let r1 = take5("r-0001.json");
    assert!(s(&r1, "stare") == "REFUZAT" && s(&r1, "motiv").starts_with("actualizeaza: forma"), "test: live actualizeaza: forma: {:?}", s(&r1, "motiv"));
    let r2 = take5("r-0002.json");
    assert!(code(&r2) == Some(0) && s(&r2, "iesire").contains("(proba QEMU)") && s(&r2, "iesire").contains("se reia dupa pornire cu nr 3"), "test: live actualizeaza: {:?}", s(&r2, "iesire"));
    assert!(s(&take5("puls.json"), "stare").starts_with("repornire in os-999"), "test: live actualizeaza: pulsul nu spune repornirea");
    let (sum6, from_list) = shell::live::test_resume().expect("test: live reluare");
    assert!(from_list && sum6.session == sum5.session && sum6.ran == 3 && sum6.refused == 1 && sum6.restart.is_none() && sum6.end.starts_with("gata"), "test: live reluare: {:?}", sum6);
    assert!(fs::kind("/etc/hub/live/reluare.txt").is_err(), "test: live reluare: reluare.txt a ramas (s-ar relua la fiecare pornire)");
    let note = take5("reluare-1.json");
    let num = |v: &cyber_json::Value, k: &str| v.get(k).and_then(cyber_json::Value::as_i64);
    assert!(num(&note, "reluare") == Some(1) && num(&note, "astept_nr") == Some(3) && num(&note, "dupa_nr") == Some(2) && s(&note, "ceruta") == "os-999", "test: live reluare: reluare-1.json: {:?}", note);
    let r3 = take5("r-0003.json");
    assert!(code(&r3) == Some(0) && s(&r3, "iesire").contains("cyber-universe"), "test: live reluare: stare dupa reluare: {:?}", s(&r3, "iesire"));
    let p = take5("puls.json");
    assert!(s(&p, "stare").starts_with("incheiata: gata") && num(&p, "astept_nr") == Some(5) && num(&p, "rulate") == Some(3) && num(&p, "puls").unwrap_or(0) >= 2, "test: live reluare: pulsul de sfarsit: {:?}", p);
    assert!(shell::live::test_resume().is_err(), "test: live reluare: a doua reluare fara reluare.txt");
    info!("test: live: actualizeaza prin canal + sesiunea reluata dupa repornire (acelasi nume, nr 3, reluare-1.json, pulsul) OK");
    // P6-132 (C-159 step 3, part 3): files through the channel — `salveaza` in schimb/ (/etc/schimb here), `citeste` of
    // the same file (shown in `iesire`, the same bytes in the hub as fisier-0002.bin), the folder listed; the live key,
    // a save outside schimb/ and one with `..` refused at the gate.
    let sum7 = shell::live::test_session(1).expect("test: sesiunea vie a sasea");
    assert!(sum7.ran == 4 && sum7.refused == 3 && sum7.unsent == 0 && sum7.end.starts_with("gata"), "test: live fisiere: {:?}", sum7);
    let take7 = |name: &str| {
        let remote = alloc::format!("live/{}/{}", sum7.session, name);
        let local = alloc::format!("/etc/live7-{}", name);
        let id = proc::spawn_path("/bin/gh-ia", &["gh-ia", "--live-ia", &remote, &local]).expect("test: /bin/gh-ia");
        assert!(proc::wait_child(id) == 0, "test: live fisiere: {} lipseste din hub", remote);
        fs::read_all(&local).unwrap_or_default()
    };
    let json7 = |name: &str| {
        let r = alloc::string::String::from_utf8(take7(name)).unwrap_or_default();
        cyber_json::parse(&r).unwrap_or_else(|_| panic!("test: live fisiere: {} nu e JSON: {}", name, r))
    };
    let want_text = "salut din hub\nrandul 2 ăîșț\n";
    assert!(fs::read_all("/etc/schimb/nota.txt").ok().as_deref() == Some(want_text.as_bytes()), "test: live fisiere: nota.txt pe stick");
    let r1 = json7("r-0001.json");
    assert!(code(&r1) == Some(0) && s(&r1, "iesire").starts_with("salveaza: /etc/schimb/nota.txt (") && s(&r1, "iesire").contains("fisier nou"), "test: live salveaza: {:?}", s(&r1, "iesire"));
    let r2 = json7("r-0002.json");
    let e2 = s(&r2, "iesire");
    assert!(code(&r2) == Some(0) && e2.starts_with("citeste: /etc/schimb/nota.txt -> fisier-0002.bin (") && e2.ends_with(&alloc::format!("== continut ==\n{}", want_text)), "test: live citeste: {:?}", e2);
    assert!(take7("fisier-0002.bin") == want_text.as_bytes(), "test: live citeste: fisier-0002.bin difera");
    let r3 = json7("r-0003.json");
    assert!(code(&r3) == Some(0) && s(&r3, "iesire").starts_with("citeste: dosarul /etc/schimb (1 intrari)") && s(&r3, "iesire").contains("nota.txt  "), "test: live citeste dosar: {:?}", s(&r3, "iesire"));
    for (nr, want) in [(4, "citeste: fisier secret"), (5, "salveaza: doar direct in"), (6, "salveaza: calea trebuie")] {
        let r = json7(&alloc::format!("r-{:04}.json", nr));
        assert!(s(&r, "stare") == "REFUZAT" && s(&r, "motiv").starts_with(want), "test: live fisiere: r-{:04}: {:?}", nr, s(&r, "motiv"));
    }
    assert!(fs::kind("/etc/hub/x.txt").is_err() && fs::kind("/etc/auto/x").is_err(), "test: live fisiere: s-a scris in afara schimb/");
    info!("test: live: fisiere prin canal (salveaza in schimb/, citeste fisier + dosar, cheia si alte dosare refuzate) OK");
}

/// HTTPS with real web sites (P6-02): /bin/fetch resolves the name, connects through QEMU's network to the
/// internet and verifies the certificate against the Mozilla roots in /etc/certs (only those, no test root).
#[cfg(feature = "test-https-real")]
fn test_https_real() {
    assert!(net::wait_ready(5000), "test: DHCP nu a dat nicio adresa");
    for url in ["https://example.com/", "https://github.com/robots.txt"] {
        let start = arch::x86_64::apic::ticks();
        let id = proc::spawn_path("/bin/fetch", &["fetch", url]).expect("test: /bin/fetch");
        let code = proc::wait_child(id);
        let ms = (arch::x86_64::apic::ticks() - start) * 1000 / arch::x86_64::apic::HZ;
        info!("test: fetch {} a iesit cu codul {} in {} ms", url, code, ms);
    }
}

/// Our own cryptography (crypto/, D-011): every official test vector, then the SHA-256 speed.
#[cfg(feature = "test-crypto")]
fn test_crypto() {
    use cyber_crypto::{Digest, sha2::Sha256};
    let ticks = arch::x86_64::apic::ticks();
    match cyber_crypto::vectors::self_test() {
        Ok(n) => info!("crypto: {} vectori oficiali trecuti (SHA-256/384/512, HMAC, HKDF, TLS 1.3, X25519, ChaCha20-Poly1305, RSA, ECDSA P-256/P-384, X.509)", n),
        Err(name) => panic!("crypto: vectorul {} a esuat", name),
    }
    let ms = (arch::x86_64::apic::ticks() - ticks) * 1000 / arch::x86_64::apic::HZ;
    let block = alloc::vec![0x5Au8; 1 << 20];
    let start = arch::x86_64::apic::ticks();
    let mut h = Sha256::new();
    for _ in 0..4 {
        h.update(&block);
    }
    core::hint::black_box(h.finish());
    let t = ((arch::x86_64::apic::ticks() - start) * 1000 / arch::x86_64::apic::HZ).max(1);
    // ChaCha20-Poly1305 over 4 MiB, in 16 KiB pieces (the largest TLS record).
    let mut block = block;
    let start = arch::x86_64::apic::ticks();
    for _ in 0..4 {
        for piece in block.chunks_mut(16 * 1024) {
            core::hint::black_box(cyber_crypto::aead::seal(&[7; 32], &[1; 12], &[], piece));
        }
    }
    let t2 = ((arch::x86_64::apic::ticks() - start) * 1000 / arch::x86_64::apic::HZ).max(1);
    info!("crypto: vectori in {} ms; SHA-256: {} MiB/s, ChaCha20-Poly1305: {} MiB/s (in emulare)", ms, 4 * 1000 / t, 4 * 1000 / t2);
}

/// Draws a known scene in a back buffer, checks pixels, the changed area and the copy to the screen,
/// and measures how many full-screen frames per second the CPU can draw and copy.
#[cfg(feature = "qemu-test")]
fn test_canvas() {
    use gfx::canvas::{Canvas, Rect};
    let mut c = Canvas::new(200, 100, 0x000000);
    assert!(c.take_dirty() == Some(Rect::new(0, 0, 200, 100)), "o panza noua trebuie redesenata toata");
    c.fill(Rect::new(10, 10, 50, 20), 0xFF0000);
    c.outline(Rect::new(100, 10, 40, 30), 2, 0x00FF00);
    c.line(0, 99, 199, 0, 0x0000FF);
    let sprite = [0x123456, 0xABCDEF, 0xABCDEF, 0x123456];
    c.blit(180, 80, 2, 2, &sprite, Some(0xABCDEF));
    let w = c.text(20, 60, "Cyber", 0xFFFFFF, 2);
    assert!(c.pixel(10, 10) == Some(0xFF0000) && c.pixel(59, 29) == Some(0xFF0000) && c.pixel(60, 30) == Some(0), "dreptunghi");
    assert!(c.pixel(100, 10) == Some(0x00FF00) && c.pixel(101, 39) == Some(0x00FF00) && c.pixel(120, 25) == Some(0), "contur");
    assert!(c.pixel(0, 99) == Some(0x0000FF) && c.pixel(199, 0) == Some(0x0000FF), "capetele liniei");
    assert!(c.pixel(180, 80) == Some(0x123456) && c.pixel(181, 80) == Some(0), "imagine cu transparenta");
    assert!(w == 5 * 12, "latimea textului");
    assert!(c.take_dirty() == Some(Rect::new(0, 0, 200, 100)), "zona schimbata");
    c.fill(Rect::new(30, 40, 5, 5), 0x808080);
    assert!(c.take_dirty() == Some(Rect::new(30, 40, 5, 5)), "doar zona noua");

    // Romanian letters: the comma below Ș, the breve over ă, and a box for a character the font lacks.
    let mut t = Canvas::new(40, 10, 0);
    t.text(0, 0, "Șă§", 0xFFFFFF, 1);
    let lit = |x, y| t.pixel(x, y) == Some(0xFFFFFF);
    assert!(lit(2, 8) && lit(1, 9) && !lit(2, 0), "Ș: virgula de dedesubt");
    assert!(lit(6, 0) && lit(10, 0) && lit(7, 1) && lit(6, 6), "ă: caciula");
    assert!((12..17).all(|x| lit(x, 1)) && lit(12, 4) && !lit(14, 4), "caracter necunoscut: chenar");
    let mut g = Canvas::new(6, 10, 0);
    g.text(0, 0, "g", 0xFFFFFF, 1);
    let lit_g = |x, y| g.pixel(x, y) == Some(0xFFFFFF);
    assert!(lit_g(1, 9) && lit_g(3, 9) && lit_g(4, 8) && !lit_g(1, 2), "g: coada sub rand");

    // Copy to the screen (bottom-right corner) and read it back.
    let on_screen = gfx::console::with_console(|slot| {
        let fb = slot.as_mut()?.framebuffer();
        let (x, y) = (fb.width - 200, fb.height - 100);
        let mut scene = Canvas::new(200, 100, 0x203040);
        scene.fill(Rect::new(10, 10, 50, 20), 0xFF0000);
        scene.present(fb, x, y);
        Some((fb.pixel(x + 10, y + 10), fb.pixel(x + 5, y + 5)))
    });
    if let Some(p) = on_screen {
        assert!(p == (Some(0xFF0000), Some(0x203040)), "copierea pe ecran: {:x?}", p);
    }

    // Speed: full-screen frames (draw everything + copy everything) in half a second.
    let fps = gfx::console::with_console(|slot| {
        let fb = slot.as_mut()?.framebuffer();
        let (w, h) = (fb.width, fb.height);
        let mut frame = Canvas::new(w, h, 0);
        let start = arch::x86_64::apic::ticks();
        let mut frames = 0u64;
        while arch::x86_64::apic::ticks() < start + arch::x86_64::apic::HZ / 2 {
            frame.fill(Rect::new(0, 0, w, h), 0x0010_1828 + frames as u32 % 16);
            frame.present(fb, 0, 0);
            frames += 1;
        }
        Some(frames * 2)
    });
    info!("test: grafica OK (desen in memorie, zone schimbate, diacritice, copiere pe ecran; {} cadre/s pe tot ecranul)", fps.unwrap_or(0));
    println!("Diacritice: ă â î ș ț  Ă Â Î Ș Ț");
}

/// Runs the `hello` program (an ELF file from the initrd) and checks that damaged ELF files are refused.
#[cfg(feature = "qemu-test")]
fn test_elf() {
    use proc::{SpawnError, elf::ElfError};
    let file = fs::read_all("/bin/hello").expect("test: /bin/hello lipseste din initrd");
    let hello = &file[..];
    // P6-546: a program the scenario stopped may still be closing; the memory it gives back must not be counted here.
    while sched::alive() > 1 {
        sched::sleep_ms(10);
    }
    let free_before = mem::frame::free_frames();
    let id = proc::spawn_elf(hello, &["hello"]).expect("test: hello nu porneste");
    let code = proc::wait(id);
    assert!(code == 0, "hello a iesit cu {}", code);

    let mut bad = alloc::vec::Vec::from(hello);
    bad[18] = 0x28; // machine: ARM
    let r = proc::spawn_elf(&bad, &[]);
    assert!(matches!(r, Err(SpawnError::BadElf(ElfError::NotX86_64))), "ELF stricat acceptat: {:?}", r);
    info!("test: ELF stricat refuzat ({})", ElfError::NotX86_64.message());
    bad[18] = 0x3E;
    bad[0] = 0;
    assert!(matches!(proc::spawn_elf(&bad, &[]), Err(SpawnError::BadElf(ElfError::NotElf))), "fisier non-ELF acceptat");
    drop(bad);
    assert!(matches!(proc::spawn_elf(&hello[..40], &[]), Err(SpawnError::BadElf(ElfError::TooSmall))), "fisier trunchiat acceptat");

    while sched::alive() > 1 {
        sched::sleep_ms(10);
    }
    let free_after = mem::frame::free_frames();
    assert!(free_after == free_before, "cadre pierdute dupa ELF: {} inainte, {} dupa", free_before, free_after);
    info!("test: ELF OK (hello a iesit cu 0, fisierele stricate refuzate, memoria eliberata)");
}

/// `/bin/cat` (a separate program) opens and reads files through system calls; a missing file gives exit 1.
#[cfg(feature = "qemu-test")]
fn test_user_files() {
    let free_before = mem::frame::free_frames();
    let id = proc::spawn_path("/bin/cat", &["cat", "/etc/motd"]).expect("test: /bin/cat nu porneste");
    assert!(proc::wait(id) == 0, "cat /etc/motd nu a iesit cu 0");
    let id = proc::spawn_path("/bin/cat", &["cat", "/nu/exista", "/etc"]).expect("test: /bin/cat nu porneste");
    assert!(proc::wait(id) == 1, "cat pe fisiere lipsa nu a iesit cu 1");
    assert!(matches!(proc::spawn_path("/bin/lipsa", &[]), Err(proc::SpawnError::NotFound(_))), "program lipsa pornit");
    while sched::alive() > 1 {
        sched::sleep_ms(10);
    }
    let free_after = mem::frame::free_frames();
    assert!(free_after == free_before, "cadre pierdute dupa cat: {} inainte, {} dupa", free_before, free_after);
    info!("test: fisiere din programe OK (cat /etc/motd; erori: cod 1)");
}

/// Waits for the mouse events the test harness sends (a movement, then a left click) and logs them.
#[cfg(feature = "test-mouse")]
fn test_mouse() {
    serial_println!("TASTATURA: astept taste"); // the harness sends its monitor commands now
    let deadline = arch::x86_64::apic::ticks() + 10 * arch::x86_64::apic::HZ;
    let mut got = alloc::vec::Vec::new();
    while got.len() < 2 && arch::x86_64::apic::ticks() < deadline {
        match input::read_mouse() {
            Some(e) => {
                info!("MOUSE: dx={} dy={} butoane={}", e.dx, e.dy, e.buttons);
                got.push(e);
            }
            None => sched::sleep_ms(10),
        }
    }
    assert!(got.len() == 2, "test: {} evenimente de mouse primite (asteptat 2)", got.len());
    // P6-706: the harness turns the wheel once away from the user (`mouse_move 0 0 1`): PS/2 (4-byte packets after the
    // IntelliMouse knock) and USB (the fourth byte of the report) both give +1.
    let mut wheel = 0;
    while wheel == 0 && arch::x86_64::apic::ticks() < deadline + 5 * arch::x86_64::apic::HZ {
        wheel = input::take_wheel();
        if wheel == 0 {
            sched::sleep_ms(10);
        }
    }
    info!("MOUSE: rotita={:+}", wheel);
    assert!(wheel == 1, "test: rotita: {} (asteptat +1)", wheel);
    // RO74-4: the checks on the wheel byte. PS/2 ID 3: -8..=7, else the packet is out of step; ID 4: bits 6 / 7 are 0.
    use drivers::mouse::ps2_wheel;
    let ps2 = [(0x01, 3, Some(1)), (0xFF, 3, Some(-1)), (0xF8, 3, Some(-8)), (0x07, 3, Some(7)), (0x08, 3, None), (0x80, 3, None),
        (0x0F, 4, Some(-1)), (0x31, 4, Some(1)), (0x40, 4, None), (0x8F, 4, None)];
    for (z, id, want) in ps2 {
        assert!(ps2_wheel(z, id) == want, "test: ps2_wheel({:#x}, id {}) = {:?}, asteptat {:?}", z, id, ps2_wheel(z, id), want);
    }
    // USB: a large value is not a turn; the same non-zero byte in SAME_MAX reports in a row switches the wheel off
    // until the byte is 0 again.
    use drivers::usb::hid::WheelFilter;
    let mut f = WheelFilter::default();
    assert!(f.take(1, true) == 1 && f.take(0xFF, true) == -1 && f.take(9, true) == 0 && f.take(0xF7, true) == 0 && f.take(8, true) == 8, "test: rotita USB, valorile");
    let mut f = WheelFilter::default();
    let ghost: i32 = (0..WheelFilter::SAME_MAX + 20).map(|_| f.take(3, true)).sum();
    assert!(f.off() && ghost == 3 * (WheelFilter::SAME_MAX as i32 - 1), "test: octetul 3 fix: {} trepte, oprita {}", ghost, f.off());
    assert!(f.take(0, false) == 0 && !f.off() && f.take(1, false) == 1, "test: rotita USB nu revine dupa 0");
    // RO76-1: a long steady scroll with the mouse at rest (one report per notch, +1 each, no 0 between) is not a ghost.
    let mut f = WheelFilter::default();
    let steady: i32 = (0..200).map(|_| f.take(1, false)).sum();
    assert!(!f.off() && steady == 200, "test: rotita USB oprita la o derulare lunga: {} din 200 trepte", steady);
    info!("MOUSE: rotita verificata (PS/2 {} pachete, USB: fantoma oprita dupa {} rapoarte)", ps2.len(), WheelFilter::SAME_MAX);
    info!("test: mouse OK");
}

/// P6-80: the harness plugs a USB mouse in after start-up, moves it and clicks, then unplugs it. The mouse must be
/// found and started by the port watch, both events must come over USB, and the unplug must free its slot.
#[cfg(feature = "test-usb-hotplug")]
fn test_usb_hotplug() {
    use core::sync::atomic::Ordering;
    let usb_mice = || drivers::usb::devices().iter().filter(|d| d.class == (0x03, 0x01, 0x02)).count();
    assert!(usb_mice() == 0, "test: mouse USB prezent inainte de conectare");
    serial_println!("TASTATURA: astept taste"); // the harness sends its monitor commands now
    let hz = arch::x86_64::apic::HZ;
    let deadline = arch::x86_64::apic::ticks() + 15 * hz;
    while usb_mice() == 0 && arch::x86_64::apic::ticks() < deadline {
        sched::sleep_ms(50);
    }
    assert!(usb_mice() == 1, "test: mouse-ul USB conectat dupa pornire nu a fost gasit");
    info!("test: mouse USB conectat dupa pornire gasit");
    let mut got = 0;
    while got < 2 && arch::x86_64::apic::ticks() < deadline {
        match input::read_mouse() {
            Some(e) => {
                info!("MOUSE: dx={} dy={} butoane={}", e.dx, e.dy, e.buttons);
                got += 1;
            }
            None => sched::sleep_ms(10),
        }
    }
    let reports = drivers::usb::hid::MOUSE_REPORTS.load(Ordering::Relaxed);
    assert!(got == 2 && reports >= 2, "test: {} evenimente de mouse, {} rapoarte USB (asteptat 2 si 2)", got, reports);
    info!("test: {} rapoarte de la mouse-ul USB", reports);
    while usb_mice() != 0 && arch::x86_64::apic::ticks() < deadline {
        sched::sleep_ms(50);
    }
    assert!(usb_mice() == 0, "test: mouse-ul USB scos nu a disparut din lista");
    info!("test: usb conectare/deconectare OK");
}

/// RO65-3 (P6-679): a new window stays whole on the screen however many are open; a small one is still centred and
/// moved 30 px for each open window; one bigger than the screen starts at its corner.
#[cfg(feature = "test-windows")]
fn test_window_place() {
    use ui::server::{BORDER, TITLE_H};
    for (sw, sh) in [(1024usize, 768usize), (1280, 800), (960, 600)] {
        for open in 0..10 {
            let (x, y) = ui::place(sw, sh, 960, 600, open);
            assert!(x + 960 + 2 * BORDER <= sw.max(960 + 2 * BORDER), "test: {}x{}, {} deschise: x = {} iese din ecran", sw, sh, open, x);
            assert!(y + 600 + TITLE_H + BORDER <= sh.max(600 + TITLE_H + BORDER), "test: {}x{}, {} deschise: y = {} iese din ecran", sw, sh, open, y);
        }
    }
    let (rx, ry) = (1024 - 302, 768 - 223);
    assert_eq!(ui::place(1024, 768, 300, 200, 0), (rx / 2, ry / 2), "test: fereastra mica, centrata");
    assert_eq!(ui::place(1024, 768, 300, 200, 3), (rx / 2 + 90, ry / 2 + 90), "test: fereastra mica, mutata 3 x 30 px");
    assert_eq!(ui::place(800, 600, 960, 600, 2), (0, 0), "test: fereastra mai mare decat ecranul");
    assert_eq!(ui::place(1024, 768, 960, 600, 0), (31, 72), "test: Kronos pe 1024 x 768, prima fereastra");
    assert_eq!(ui::place(1024, 768, 960, 600, 3), (62, 145), "test: Kronos pe 1024 x 768, a patra fereastra");
    info!("test: ferestre noi intregi pe ecran (RO65-3: 1024 x 768, 1280 x 800, 960 x 600, 0-9 deschise) OK");
}

/// Two windows; the harness types two keys (they must reach the focused window) and drags the top window by
/// its title bar with the mouse. The screen is read back to check where each window ended up; then the
/// first window is closed with its close button (synthetic mouse events).
#[cfg(feature = "test-windows")]
fn test_windows() {
    use gfx::canvas::Rect;
    use input::MouseEvent;
    use ui::server::{BORDER, DESKTOP, Server, TITLE_H};
    const GREEN: u32 = 0x30A050;
    const ORANGE: u32 = 0xE0A030;
    let mut s = Server::new().expect("test: niciun ecran pentru ferestre");
    let (cx, cy) = s.cursor();
    let a = s.create("Fereastra 1", cx - 250, cy - 150, 300, 180);
    let b = s.create("Fereastra 2", cx - 30, cy - 10, 300, 180); // the cursor is on its title bar
    s.window_mut(a).unwrap().client.fill(Rect::new(0, 0, 300, 180), GREEN);
    s.window_mut(b).unwrap().client.fill(Rect::new(0, 0, 300, 180), ORANGE);
    s.present();
    let screen = |x: usize, y: usize| gfx::console::with_console(|c| c.as_mut().and_then(|c| c.framebuffer().pixel(x, y)));
    assert!(screen(cx, cy + 50) == Some(ORANGE) && screen(cx - 100, cy - 100) == Some(GREEN), "ferestrele nu apar pe ecran");

    serial_println!("TASTATURA: astept taste"); // the harness types h, i, then presses, moves (100, 50), releases
    let deadline = arch::x86_64::apic::ticks() + 10 * arch::x86_64::apic::HZ;
    let target = (cx + 70, cy + 40);
    let mut keys = alloc::vec::Vec::new();
    loop {
        s.pump();
        while let Some(ui::server::Event::Key(k)) = s.next_event(b) {
            keys.push(k);
        }
        let r = s.window(b).unwrap().outer();
        if (r.x, r.y) == target && keys.len() >= 2 && input::read_mouse().is_none() {
            break;
        }
        assert!(arch::x86_64::apic::ticks() < deadline, "test: fereastra 2 la ({}, {}), asteptat {:?}; taste {:?}", r.x, r.y, target, keys);
        sched::sleep_ms(10);
    }
    sched::sleep_ms(300); // the button release arrives last
    s.pump();
    use drivers::keyboard::Key;
    assert!(keys == [Key::Char('h'), Key::Char('i')], "tastele nu au ajuns la fereastra activa: {:?}", keys);
    info!("FERESTRE: fereastra 2 mutata la ({}, {}), tastele h i primite", target.0 - cx, target.1 - cy);
    let ok = [
        (cx + 100, cy + 100, ORANGE, "fereastra 2 in locul nou"),
        (cx + 10, cy + 100, DESKTOP, "locul vechi al ferestrei 2 (fundal)"),
        (cx + 10, cy + 20, GREEN, "fereastra 1 descoperita"),
        (cx + 70 + 5, cy + 40 + TITLE_H + 5, ORANGE, "coltul ferestrei 2"),
        (cx + 70 + 5, cy + 40 + 5, ui::server::TITLE_FOCUSED, "bara de titlu activa"),
    ];
    for (x, y, want, what) in ok {
        let got = screen(x, y);
        assert!(got == Some(want), "{}: pixel ({}, {}) = {:x?}, asteptat {:x}", what, x, y, got, want);
    }
    assert!(s.focused() == Some(b), "focus gresit");

    // Click on window 1 (raises it), then on its close button.
    let click = |s: &mut Server, x: usize, y: usize| {
        let (px, py) = s.cursor();
        s.handle_mouse(MouseEvent { dx: (x as isize - px as isize) as i16, dy: (y as isize - py as isize) as i16, buttons: 0 });
        s.handle_mouse(MouseEvent { dx: 0, dy: 0, buttons: 1 });
        s.handle_mouse(MouseEvent { dx: 0, dy: 0, buttons: 0 });
        s.present();
    };
    click(&mut s, cx + 10, cy + 20);
    assert!(s.focused() == Some(a), "clic pe fereastra 1: nu a primit focusul");
    let (title_a, title_b) = (screen(cx - 250 + 5, cy - 150 + 5), screen(cx + 70 + 5, cy + 40 + 5));
    assert!(title_a == Some(ui::server::TITLE_FOCUSED) && title_b == Some(ui::server::TITLE_IDLE), "culorile barelor de titlu");
    let r = s.window(a).unwrap().outer();
    click(&mut s, r.x + r.w - 3 - 8 - BORDER, r.y + TITLE_H / 2);
    assert!(s.window(a).is_none() && s.focused() == Some(b), "butonul de inchidere nu a inchis fereastra 1");
    assert!(screen(cx - 100, cy - 100) == Some(DESKTOP) && screen(cx + 100, cy + 100) == Some(ORANGE), "dupa inchidere");
    // RO74-5: turns for a window that does not read its events are added up in one event, not queued one per turn
    // (at most 127 either way: 500 up = 127, then 3 down = 124).
    while s.next_event(b).is_some() {}
    let rb = s.window(b).unwrap().outer();
    s.point(Some((rb.x + 40, rb.y + TITLE_H + 30)), 0);
    for _ in 0..500 {
        s.handle_wheel(1);
    }
    s.handle_wheel(-3);
    let first = s.next_event(b);
    assert!(matches!(first, Some(ui::server::Event::Wheel { notches: 124, .. })) && s.next_event(b).is_none(), "rotita: {:?} (asteptat un singur eveniment, 127 - 3 = 124)", first);
    s.handle_wheel(2);
    s.handle_key(Key::Char('z'));
    s.handle_wheel(1);
    s.handle_wheel(-1);
    s.handle_wheel(1);
    let got: alloc::vec::Vec<_> = core::iter::from_fn(|| s.next_event(b)).collect();
    assert!(matches!(got[..], [ui::server::Event::Wheel { notches: 2, .. }, ui::server::Event::Key(Key::Char('z')), ui::server::Event::Wheel { notches: 1, .. }]), "rotita cu o tasta la mijloc: {:?}", got);
    s.handle_wheel(2);
    s.handle_wheel(-2);
    assert!(s.next_event(b).is_none(), "rotita dusa si intoarsa: a ramas un eveniment");
    info!("FERESTRE: rotita adunata (501 trepte = un eveniment)");
    info!("test: ferestre OK (mutare cu mouse-ul, focus, taste, inchidere; pixeli verificati)");
    test_window_place();
}

/// `/bin/demo` opens a window through system calls; the screen must show its picture. The harness clicks
/// in the middle of the screen (inside the window) and types `q`; the program reports both and exits,
/// its window closes and the text console gets the screen back.
#[cfg(feature = "test-appwindow")]
fn test_appwindow() {
    let id = proc::spawn_path("/bin/demo", &["demo"]).expect("test: /bin/demo nu porneste");
    let screen = |x: usize, y: usize| gfx::console::with_console(|c| c.as_mut().and_then(|c| c.framebuffer().pixel(x, y)));
    let deadline = arch::x86_64::apic::ticks() + 5 * arch::x86_64::apic::HZ;
    let (ox, oy) = loop {
        if let Some((x, y)) = ui::window_of(id) {
            if screen(x + 30, y + 30) == Some(0xE03030) {
                break (x, y);
            }
        }
        assert!(arch::x86_64::apic::ticks() < deadline, "test: fereastra programului demo nu apare");
        sched::sleep_ms(10);
    };
    assert!(screen(ox + 200, oy + 150) == Some(0x203050) && screen(ox + 119, oy + 79) == Some(0xE03030)
        && screen(ox + 120, oy + 80) == Some(0x203050), "pixelii ferestrei demo");
    info!("FEREASTRA PROGRAM: continut la ({}, {}), pixeli corecti", ox, oy);
    serial_println!("TASTATURA: astept taste"); // the harness clicks, then types q
    let code = proc::wait(id);
    assert!(code == 0, "demo a iesit cu {}", code);
    let deadline = arch::x86_64::apic::ticks() + arch::x86_64::apic::HZ;
    while ui::running() {
        assert!(arch::x86_64::apic::ticks() < deadline, "serverul grafic nu s-a oprit dupa ultima fereastra");
        sched::sleep_ms(10);
    }
    println!("Consola a revenit dupa fereastra programului.");
    info!("test: ferestre pentru programe OK (fereastra prin apeluri de sistem, clic, tasta, inchidere la iesire)");
}

/// The desktop program: its bar appears; the harness clicks Start with the mouse; the menu opens; a
/// (simulated) click on `demo` starts it; `q` closes it; a screenshot is taken; Escape closes the desktop.
#[cfg(feature = "test-desktop")]
fn test_desktop() {
    use drivers::keyboard::{Key, push_key};
    use input::{MouseEvent, push_mouse};
    // P6-660 (C-215 (B)): the dark theme's bar, Start button and menu in the proposal's palette (`user/src/tema.rs` DARK).
    const BAR: u32 = 0x0A1329;
    const START: u32 = 0x22D3EE;
    const MENU: u32 = 0x0D1A36;
    let screen = |x: usize, y: usize| gfx::console::with_console(|c| c.as_mut().and_then(|c| c.framebuffer().pixel(x, y)));
    let wait_for = |what: &str, ok: &dyn Fn() -> bool| {
        let deadline = arch::x86_64::apic::ticks() + 10 * arch::x86_64::apic::HZ;
        while !ok() {
            assert!(arch::x86_64::apic::ticks() < deadline, "test desktop: {}", what);
            sched::sleep_ms(10);
        }
    };
    let used_before = mem::frame::used_frames();
    let id = proc::spawn_path("/bin/desktop", &["desktop"]).expect("test: /bin/desktop nu porneste");
    let (_, h) = ui::screen_size().expect("test: fara ecran");
    wait_for("bara de jos nu apare", &|| screen(2, h - 2) == Some(BAR) && screen(10, h - 16) == Some(START));
    let (heap_used, heap_mapped) = mem::heap::stats();
    info!(
        "metrici: desktop pornit: +{} KiB memorie (program + server grafic); heap {} / {} KiB; total folosit {} MiB",
        (mem::frame::used_frames() - used_before) * mem::map::PAGE_SIZE / 1024,
        heap_used / 1024,
        heap_mapped / 1024,
        mem::frame::used_frames() * mem::map::PAGE_SIZE / (1024 * 1024)
    );
    serial_println!("TASTATURA: astept taste"); // the harness moves the mouse onto Start and clicks
    wait_for("meniul nu se deschide", &|| screen(150, h - 32 - 6) == Some(MENU));
    // P6-568: the categories are on the left (24 pixels each, 4 of margin under the menu's first line, which is found on
    // the screen, left of the rows); the cursor is on Start (46, h - 16). Every program of /bin is in some category.
    let top = (0..h - 34).rev().find(|y| screen(6, *y) != Some(MENU)).expect("test: meniul nu are capat");
    assert!(screen(6, top) == Some(START), "test: prima linie a meniului: {:x?}", screen(6, top));
    let click = |x: usize, y: usize| {
        let (cx, cy) = ui::cursor().expect("test: cursorul");
        push_mouse(MouseEvent { dx: (x as isize - cx as isize) as i16, dy: (y as isize - cy as isize) as i16, buttons: 0 });
        push_mouse(MouseEvent { dx: 0, dy: 0, buttons: 1 });
        push_mouse(MouseEvent { dx: 0, dy: 0, buttons: 0 });
        sched::sleep_ms(300);
    };
    let row = |i: usize| top + 4 + i * 24 + 12;
    let start = proc::list().len();
    click(120, row(5)); // Sistem (P6-678: after the new category "Kronos", the fourth)
    serial_println!("MENIU: captura");
    sched::sleep_ms(1500); // the harness saves the screen now
    assert!(screen(230, row(5)) == Some(START), "test: categoria aleasa nu e marcata");
    click(120, row(12)); // under the categories: nothing
    assert!(proc::list().len() == start && screen(150, h - 32 - 6) == Some(MENU), "test: un clic pe gol");
    // By keys: Escape closes only the menu, Up opens it on the same category, Down goes to Jocuri, then Consola si probe.
    push_key(Key::Escape);
    wait_for("Esc nu inchide meniul", &|| screen(150, h - 32 - 6) != Some(MENU));
    assert!(proc::list().iter().any(|(p, _)| *p == id), "test: Esc a inchis desktopul cu meniul deschis");
    push_key(Key::Up);
    wait_for("sageata sus nu deschide meniul", &|| screen(230, row(5)) == Some(START));
    push_key(Key::Down);
    push_key(Key::Down);
    wait_for("sagetile nu merg prin categorii", &|| screen(230, row(7)) == Some(START));
    push_key(Key::Right);
    push_key(Key::Down);
    wait_for("sagetile nu merg prin programe", &|| screen(590, row(1)) == Some(START));
    // `demo` is the first of the last category.
    click(400, row(0));
    let demo_up = || ui::top_window().is_some_and(|(o, (x, y))| o != id && screen(x + 30, y + 30) == Some(0xE03030));
    wait_for("programul demo nu porneste din meniu", &demo_up);
    assert!(screen(150, h - 32 - 6) != Some(MENU), "meniul a ramas deschis");
    // P6-696 (C-215 (B)): every open window has a label on the bar after Cauta (from x = 194, 180 px apart while they fit; the pixels are read left of the text, at x + 2);
    // the one in front in the buttons' colour with a gold line under it; a click on a label brings its window in front.
    const GOLD: u32 = 0xF5B942;
    let demo = ui::top_window().map(|(o, _)| o).unwrap_or(0);
    let label = |x: usize, front: bool| if front { screen(x, h - 16) == Some(START) && screen(x, h - 6) == Some(GOLD) } else { screen(x, h - 16) == Some(MENU) };
    wait_for("eticheta lui demo nu apare pe bara", &|| label(196, true));
    let other = ui::create_window(0, "Proba bara", 200, 100).expect("test desktop: a doua fereastra");
    wait_for("a doua eticheta nu apare (in fata)", &|| label(196, false) && label(376, true));
    click(260, h - 1); // demo's label, at the very edge of the screen
    wait_for("clicul pe eticheta nu aduce demo in fata", &|| ui::top_window().is_some_and(|(o, _)| o == demo) && label(196, true) && label(376, false));
    // With a window over its place, the menu is above it and has the keys: Escape closes the menu, not the window in front.
    let (sw, _) = ui::screen_size().unwrap();
    // `ui::place` with three windows open: 244 / 2 + 3 * 30 from the top = its bottom edge is the bar's top edge.
    let over = ui::create_window(0, "Peste meniu", sw - 2, h - 23 - 244).expect("test desktop: fereastra peste meniu");
    assert!(screen(4, h - 32 - 60) == Some(0xF0F0F0) && screen(10, h - 16) == Some(START), "test desktop: fereastra nu acopera doar locul meniului");
    click(46, h - 1);
    wait_for("meniul nu e deasupra ferestrei", &|| screen(150, h - 32 - 6) == Some(MENU));
    push_key(Key::Escape);
    wait_for("Esc nu inchide meniul de deasupra ferestrei", &|| screen(150, h - 32 - 6) != Some(MENU));
    assert!(ui::top_window().is_some_and(|(o, _)| o == 0), "test desktop: Esc a ajuns la fereastra din fata");
    ui::close_window(0, over).expect("test desktop: inchid fereastra de peste meniu");
    ui::close_window(0, other).expect("test desktop: inchid a doua fereastra");
    wait_for("eticheta ferestrei inchise ramane", &|| label(196, true) && screen(376, h - 16) == Some(BAR));
    push_key(Key::Char('q'));
    wait_for("demo nu se inchide", &|| ui::top_window().is_some_and(|(o, _)| o == id));
    wait_for("eticheta lui demo ramane dupa inchidere", &|| screen(196, h - 16) == Some(BAR));
    sched::sleep_ms(100);
    serial_println!("DESKTOP: captura");
    sched::sleep_ms(1500); // the harness saves the screen now
    push_key(Key::Escape);
    assert!(proc::wait(id) == 0, "desktopul nu a iesit cu 0");
    wait_for("serverul grafic nu se opreste", &|| !ui::running());
    info!("test: desktop OK (bara, ceas, meniu Start cu mouse-ul, pornire program din meniu, etichetele programelor pe bara, Esc)");
}

/// Romanian (Standard) layout: QEMU presses the US keys [ ] \ ; ' (alone and with Shift), AltGr+E, `,
/// y and z; the kernel must get ă î â ș ț Ș Ț € „ y z.
#[cfg(feature = "test-keyboard-ro")]
fn test_keyboard_romanian() {
    use drivers::keyboard::{Key, Layout, set_layout, wait_key};
    set_layout(Layout::Ro);
    serial_println!("TASTATURA: astept taste");
    let want = ['ă', 'î', 'â', 'ș', 'ț', 'Ș', 'Ț', '€', '„', 'y', 'z'];
    let mut got = alloc::string::String::new();
    while got.chars().count() < want.len() {
        match wait_key() {
            Key::Char(c) => {
                info!("KEY: {}", c);
                got.push(c);
            }
            other => info!("KEY: {:?}", other),
        }
    }
    assert!(got.chars().eq(want.iter().copied()), "taste primite: {}", got);
    set_layout(Layout::Us);
    info!("test: tastatura romana OK ({})", got);
}

/// Waits for the keys the test harness types (h, i, Enter) and logs them.
#[cfg(feature = "test-keyboard")]
fn test_keyboard() {
    use drivers::keyboard::{Key, wait_key};
    serial_println!("TASTATURA: astept taste");
    let mut got = alloc::vec::Vec::new();
    // The harness has a time limit, so a missing key fails the test by timeout.
    while got.len() < 3 {
        let k = wait_key();
        match k {
            Key::Char(c) => info!("KEY: {}", c),
            other => info!("KEY: {:?}", other),
        }
        got.push(k);
    }
    assert!(got == [Key::Char('h'), Key::Char('i'), Key::Enter], "taste primite gresit: {:?}", got);
    info!("test: tastatura OK");
}

/// P6-391: set on the first panic; a panic inside the handler (e.g. the heap is full and the message needs memory) goes
/// straight to the end.
static PANICKING: core::sync::atomic::AtomicBool = core::sync::atomic::AtomicBool::new(false);

/// P6-391 (centre note 7 Dec 06:03): after a panic during the automatic list nobody sees the screen and the safety clock
/// thread no longer runs, so the workstation stayed in the OS all night. Here the machine restarts by itself after ~15 s
/// (busy wait on the TSC, interrupts may be off); the next boot from the stick finds `auto/in-lucru.txt` and writes
/// INTRERUPT in the report. Attended (no list) the screen keeps the message, as before.
/// P6-391: how long the screen keeps the message before the unattended restart (test builds: 1 s).
#[cfg(not(feature = "qemu-test"))]
const PANIC_REBOOT_US: u64 = 15_000_000;
#[cfg(feature = "qemu-test")]
const PANIC_REBOOT_US: u64 = 1_000_000;

/// Test builds outside a list: QEMU exits with the failure code (scenario `panic`), as before P6-391.
/// P6-472 (C-201 p.2 a): also the end of a fatal processor exception in the kernel (`idt::fatal`).
pub fn panic_end() -> ! {
    if shell::auto::unattended() {
        let t0 = time::since_boot_us();
        let mut spins: u64 = 0;
        loop {
            core::hint::spin_loop();
            spins += 1;
            match (t0, time::since_boot_us()) {
                (Some(a), Some(b)) if b.saturating_sub(a) >= PANIC_REBOOT_US => break,
                (None, _) | (_, None) if spins > 300_000_000 => break,
                _ => {}
            }
        }
        power::reboot(None)
    }
    #[cfg(feature = "qemu-test")]
    qemu::exit(qemu::ExitCode::Failed);
    #[cfg(not(feature = "qemu-test"))]
    halt_forever()
}

#[panic_handler]
fn panic(info: &core::panic::PanicInfo) -> ! {
    if PANICKING.swap(true, core::sync::atomic::Ordering::SeqCst) {
        panic_end();
    }
    // The panicking code may hold an output lock; break it so the message always gets out.
    drivers::serial::force_unlock();
    gfx::console::force_unlock();
    error!("PANIC: {}", info.message());
    if let Some(loc) = info.location() {
        error!("PANIC la {}:{}", loc.file(), loc.line());
    }
    // P6-98 (C-148 point 1): the gpu journal's held rows go to the stick first (never waits for a lock).
    drivers::gpu_i6::panic_flush();
    if shell::auto::unattended() {
        error!("PANIC in lista automata: repornesc in ~{} s (la urmatoarea pornire de pe stick raportul primeste INTRERUPT)", PANIC_REBOOT_US / 1_000_000);
    }
    panic_end()
}
