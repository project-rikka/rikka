use browser_pages::Certificate;
use rikka_web::SecurityLevel;

#[derive(Clone, Debug, Default, PartialEq, Eq)]
pub enum Security {
    #[default]
    Unknown,
    Insecure,
    Secure(Option<Certificate>),
    Broken {
        certificate: Option<Certificate>,
        mixed: bool,
        exception: bool,
    },
}

impl Security {
    pub fn new(uri: &str, security: &rikka_web::Security) -> Security {
        let certificate = || security.certificate.as_deref().map(Certificate::from_der);
        if uri.starts_with("http://") {
            return match security.level {
                SecurityLevel::Dangerous => Security::Broken {
                    certificate: None,
                    mixed: false,
                    exception: false,
                },
                SecurityLevel::None | SecurityLevel::Secure | SecurityLevel::Warning => {
                    Security::Insecure
                }
            };
        }
        if !uri.starts_with("https://") {
            return Security::Unknown;
        }
        let mixed = security.mixed_active || security.mixed_display;
        let exception = security.certificate_overridden;
        match security.level {
            SecurityLevel::None if security.certificate.is_none() => Security::Unknown,
            SecurityLevel::None | SecurityLevel::Secure if !mixed && !exception => {
                Security::Secure(certificate())
            }
            _ => Security::Broken {
                certificate: certificate(),
                mixed,
                exception,
            },
        }
    }
}
