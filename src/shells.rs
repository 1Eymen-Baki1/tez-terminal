use std::path::PathBuf;

#[derive(Clone, Debug, PartialEq)]
pub struct Shell {
    pub label: String,
    pub program: String,
    pub args: Vec<String>,
}

impl Shell {
    fn new(label: &str, program: PathBuf, args: &[&str]) -> Self {
        Self {
            label: label.into(),
            program: program.to_string_lossy().into_owned(),
            args: args.iter().map(|s| s.to_string()).collect(),
        }
    }
}

fn find(exe: &str) -> Option<PathBuf> {
    std::env::split_paths(&std::env::var_os("PATH")?)
        .map(|d| d.join(exe))
        .find(|p| p.is_file())
}

/// Bilgisayarda bulunan kabuklar: (ayar dosyasındaki kısa ad, kabuk).
#[cfg(windows)]
pub fn detect() -> Vec<(&'static str, Shell)> {
    let sys = PathBuf::from(std::env::var_os("SystemRoot").unwrap_or("C:\\Windows".into()))
        .join("System32");
    let mut out = Vec::new();
    let mut add = |id, label: &str, path: Option<PathBuf>, args: &[&str]| {
        if let Some(p) = path.filter(|p| p.is_file()) {
            out.push((id, Shell::new(label, p, args)));
        }
    };
    let ps = sys.join("WindowsPowerShell").join("v1.0").join("powershell.exe");
    add("powershell", "PowerShell", Some(ps), &["-NoLogo"]);
    // Mağaza sürümü bir kısayol dosyasıdır; is_file yine doğru döner.
    add("pwsh", "PowerShell 7", find("pwsh.exe"), &["-NoLogo"]);
    add("cmd", "CMD", Some(sys.join("cmd.exe")), &[]);
    add("wsl", "WSL", Some(sys.join("wsl.exe")), &[]);
    let git = std::env::var_os("ProgramFiles")
        .map(|p| PathBuf::from(p).join("Git").join("bin").join("bash.exe"));
    add("gitbash", "Git Bash", git, &["-i", "-l"]);
    out
}

#[cfg(not(windows))]
pub fn detect() -> Vec<(&'static str, Shell)> {
    let mut out = Vec::new();
    for (id, label, exe) in [("pwsh", "PowerShell 7", "pwsh"), ("bash", "Bash", "bash"), ("sh", "sh", "sh")] {
        if let Some(p) = find(exe) {
            out.push((id, Shell::new(label, p, &[])));
        }
    }
    out
}

/// Kabuğun komut başlangıç ve bitişlerini bildirmesi için eklenen argüman ve ortam değişkenleri.
/// Tanımadığımız ya da kendi betiğiyle açılan kabuğa dokunulmaz.
pub fn integration(shell: &Shell) -> (Vec<String>, Vec<(String, String)>) {
    let file = shell.program.rsplit(['\\', '/']).next().unwrap_or("").to_ascii_lowercase();
    match file.trim_end_matches(".exe") {
        "powershell" | "pwsh" if shell.args.iter().all(|a| a.eq_ignore_ascii_case("-nologo")) => {
            // Dosya olarak verilseydi betik çalıştırma kısıtlamasına takılırdı.
            let script = include_str!("../assets/powershell.ps1");
            let script = script.lines().map(str::trim).filter(|l| !l.is_empty()).collect::<Vec<_>>().join("\n");
            (vec!["-NoExit".into(), "-Command".into(), script], Vec::new())
        }
        "cmd" => {
            let prompt = std::env::var("PROMPT").ok().filter(|p| !p.is_empty()).unwrap_or("$P$G".into());
            let marked = format!("$e]133;D$e\\$e]133;A$e\\$e]9;9;$P$e\\{prompt}$e]133;B$e\\");
            (Vec::new(), vec![("PROMPT".into(), marked)])
        }
        _ => (Vec::new(), Vec::new()),
    }
}

/// Ayardaki adı bir kabuğa çevirir. Bulunamazsa listedeki ilk kabuk kullanılır.
pub fn choose(name: &str, list: &[(&'static str, Shell)]) -> Shell {
    if let Some((_, s)) = list.iter().find(|(id, _)| id.eq_ignore_ascii_case(name)) {
        return s.clone();
    }
    let p = PathBuf::from(name);
    if p.is_file() {
        let label = p.file_stem().map(|s| s.to_string_lossy().into_owned()).unwrap_or_default();
        return Shell::new(&label, p, &[]);
    }
    list.first()
        .map(|(_, s)| s.clone())
        .unwrap_or_else(|| Shell::new("Shell", if cfg!(windows) { "cmd.exe" } else { "/bin/sh" }.into(), &[]))
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn eklenti_yalniz_bildigimiz_kabuga_girer() {
        let sh = |p: &str, args: &[&str]| integration(&Shell::new("x", p.into(), args));
        let (args, _) = sh(r"C:\Windows\System32\WindowsPowerShell\v1.0\powershell.exe", &["-NoLogo"]);
        assert_eq!(args[..2], ["-NoExit", "-Command"]);
        // Çift tırnak ve // satır yorumu komut satırında bozulurdu.
        assert!(!args[2].contains('"') && !args[2].contains('#') && !args[2].contains('\t'));
        assert!(args[2].len() < 8000);
        assert!(sh("pwsh.exe", &["-NoLogo", "-File", "x.ps1"]).0.is_empty());
        assert!(sh(r"C:\Windows\System32\cmd.exe", &[]).1[0].1.contains("$e]133;A$e\\"));
        assert_eq!(sh("wsl.exe", &[]), (vec![], vec![]));
    }
}
