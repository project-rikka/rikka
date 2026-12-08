use installer_core::{Answers, Secret};
use rikka_app::prelude::*;

#[derive(Debug)]
pub(crate) struct Forms {
    pub(crate) backup_path: TextDocument,
    pub(crate) backup_passphrase: TextDocument,
    pub(crate) repository: TextDocument,
    pub(crate) typing: TextDocument,
    pub(crate) zone_query: TextDocument,
    pub(crate) passphrase: TextDocument,
    pub(crate) passphrase_confirm: TextDocument,
    pub(crate) full_name: TextDocument,
    pub(crate) username: TextDocument,
    pub(crate) hostname: TextDocument,
    pub(crate) password: TextDocument,
    pub(crate) password_confirm: TextDocument,
    pub(crate) root_password: TextDocument,
    pub(crate) root_password_confirm: TextDocument,
    pub(crate) revealed: bool,
}

impl Forms {
    pub(crate) fn new(answers: &Answers) -> Forms {
        let forms = Forms {
            backup_path: TextDocument::new(""),
            backup_passphrase: TextDocument::new(""),
            repository: TextDocument::new(""),
            typing: TextDocument::new(""),
            zone_query: TextDocument::new(""),
            passphrase: TextDocument::new(""),
            passphrase_confirm: TextDocument::new(""),
            full_name: TextDocument::new(""),
            username: TextDocument::new(""),
            hostname: TextDocument::new(""),
            password: TextDocument::new(""),
            password_confirm: TextDocument::new(""),
            root_password: TextDocument::new(""),
            root_password_confirm: TextDocument::new(""),
            revealed: false,
        };
        forms.load(answers);
        forms
    }

    pub(crate) fn load(&self, answers: &Answers) {
        let shown = [
            (&self.backup_path, answers.backup_path.as_str()),
            (&self.repository, answers.repository.as_str()),
            (&self.full_name, answers.full_name.as_str()),
            (&self.username, answers.username.as_str()),
            (&self.hostname, answers.hostname.as_str()),
        ];
        for (document, value) in shown {
            if document.text() != value {
                document.set_text(value);
            }
        }
    }

    pub(crate) fn commit(&self, answers: &mut Answers) {
        answers.backup_path = self.backup_path.text();
        answers.backup_passphrase = Secret::from(self.backup_passphrase.text().as_str());
        answers.repository = self.repository.text();
        answers.storage.passphrase = Secret::from(self.passphrase.text().as_str());
        answers.storage.passphrase_confirm = Secret::from(self.passphrase_confirm.text().as_str());
        answers.username = self.username.text();
        answers.hostname = self.hostname.text();
        answers.password = Secret::from(self.password.text().as_str());
        answers.password_confirm = Secret::from(self.password_confirm.text().as_str());
        answers.root_password = Secret::from(self.root_password.text().as_str());
        answers.root_password_confirm = Secret::from(self.root_password_confirm.text().as_str());
    }

    pub(crate) fn named(&self, answers: &mut Answers) {
        answers.name(&self.full_name.text());
        if self.username.text() != answers.username {
            self.username.set_text(&answers.username);
        }
    }

    pub(crate) fn wipe_secrets(&self) {
        for document in [
            &self.backup_passphrase,
            &self.passphrase,
            &self.passphrase_confirm,
            &self.password,
            &self.password_confirm,
            &self.root_password,
            &self.root_password_confirm,
        ] {
            document.reset("");
        }
    }
}
