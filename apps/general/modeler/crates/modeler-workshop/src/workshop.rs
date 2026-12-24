use std::path::{Path, PathBuf};
use std::sync::Arc;
use std::sync::mpsc::{Receiver, SendError, Sender, channel};
use std::thread::{self, JoinHandle};

use modeler_assistant::Order;
use modeler_check::Finding;
use modeler_project::{Author, Entry, Project, VersionId};
use modeler_view::Studio;
use rikka_rk3d::Document;
use rikka_tool::Reply;

use crate::line::{Base, Made};
use crate::{Told, words};

/// How the model stands, for whoever watches.
#[derive(Clone, Debug)]
pub struct Shown {
    pub document: Arc<Document>,
    pub path: Option<PathBuf>,
    pub is_modified: bool,
    /// Every version, the oldest first.
    pub history: Arc<[Entry]>,
    pub current: VersionId,
}

type Answering = Box<dyn FnOnce(Told<Reply>) + Send>;

type Making = Box<dyn FnOnce(&Document) -> Told<Document> + Send>;

/// A change someone made to a version they looked at.
pub(crate) struct Change {
    pub(crate) name: String,
    pub(crate) base: Base,
    pub(crate) make: Making,
    pub(crate) amends: Option<VersionId>,
}

enum Job {
    Order {
        author: Author,
        order: Order,
        answer: Answering,
    },
    Change {
        change: Change,
        answer: Box<dyn FnOnce(Told<Made>) + Send>,
    },
}

impl Job {
    fn refuse(self, reason: &str) {
        match self {
            Job::Order { answer, .. } => answer(Err(reason.to_owned())),
            Job::Change { answer, .. } => answer(Err(reason.to_owned())),
        }
    }
}

/// A handle to the thread that owns the model. Dropping the last one waits until the thread has
/// finished its orders and given the GPU back.
#[derive(Clone, Debug)]
pub struct Workshop {
    bench: Arc<Bench>,
}

#[derive(Debug)]
struct Bench {
    jobs: Option<Sender<Job>>,
    thread: Option<JoinHandle<()>>,
}

impl Shown {
    /// The name of the version that is shown.
    #[must_use]
    pub fn change(&self) -> &str {
        let mut entries = self.history.iter();
        let current = entries.find(|entry| entry.id == self.current);
        current.map_or("", |entry| &entry.name)
    }
}

impl Drop for Bench {
    fn drop(&mut self) {
        self.jobs = None;
        if let Some(thread) = self.thread.take()
            && thread.join().is_err()
        {
            tracing::error!("the workshop's thread panicked");
        }
    }
}

type OpenStudio = Box<dyn FnOnce() -> Told<Studio> + Send>;

impl Workshop {
    /// Opens a workshop that keeps histories in `folder` and tells `watch` about every change.
    pub fn open(
        folder: PathBuf,
        watch: impl Fn(Shown) + Send + 'static,
    ) -> std::io::Result<Workshop> {
        Workshop::with_studio(folder, watch, || Studio::open("rikka-modeler"))
    }

    pub fn with_studio(
        folder: PathBuf,
        watch: impl Fn(Shown) + Send + 'static,
        studio: impl FnOnce() -> Told<Studio> + Send + 'static,
    ) -> std::io::Result<Workshop> {
        let (jobs, orders) = channel();
        let desk = Desk {
            folder,
            author: Author::Agent,
            heard: None,
            project: None,
            studio: Opening::Closed(Box::new(studio)),
            findings: None,
            watch: Box::new(watch),
        };
        let thread = thread::Builder::new()
            .name("modeler-workshop".to_owned())
            .spawn(move || desk.work(&orders))?;
        Ok(Workshop {
            bench: Arc::new(Bench {
                jobs: Some(jobs),
                thread: Some(thread),
            }),
        })
    }

    /// Hands an order in. `answer` runs on the workshop's thread, or at once when that has ended.
    pub fn order(
        &self,
        author: Author,
        order: Order,
        answer: impl FnOnce(Told<Reply>) + Send + 'static,
    ) {
        self.hand_in(Job::Order {
            author,
            order,
            answer: Box::new(answer),
        });
    }

    /// Hands in a change the person made to `base`. `make` and `answer` run where the answer to an
    /// order does. What was changed elsewhere since then stays. While `amends` is still
    /// the last version, the change takes its place; `base` is then the version before it.
    pub fn change(
        &self,
        name: impl Into<String>,
        base: impl Into<Base>,
        amends: Option<VersionId>,
        make: impl FnOnce(&Document) -> Told<Document> + Send + 'static,
        answer: impl FnOnce(Told<Made>) + Send + 'static,
    ) {
        self.hand_in(Job::Change {
            change: Change {
                name: name.into(),
                base: base.into(),
                make: Box::new(make),
                amends,
            },
            answer: Box::new(answer),
        });
    }

    fn hand_in(&self, job: Job) {
        let left = match &self.bench.jobs {
            Some(jobs) => jobs.send(job).err().map(|SendError(job)| job),
            None => Some(job),
        };
        if let Some(job) = left {
            job.refuse("Modeler's workshop has closed");
        }
    }
}

fn guarded<T>(work: impl FnOnce() -> Told<T>) -> Told<T> {
    std::panic::catch_unwind(std::panic::AssertUnwindSafe(work))
        .unwrap_or_else(|_| Err("this failed inside Modeler; the model is as it was".to_owned()))
}

enum Opening {
    Closed(OpenStudio),
    Open(Box<Studio>),
    Failed(String),
}

pub(crate) struct Desk {
    pub(crate) folder: PathBuf,
    /// Whose order is being carried out.
    pub(crate) author: Author,
    /// The version the agent knows of.
    heard: Option<VersionId>,
    project: Option<Project>,
    studio: Opening,
    findings: Option<(Arc<Document>, Vec<Finding>)>,
    watch: Box<dyn Fn(Shown) + Send>,
}

impl Desk {
    fn work(mut self, orders: &Receiver<Job>) {
        while let Ok(job) = orders.recv() {
            match job {
                Job::Order {
                    author,
                    order,
                    answer,
                } => {
                    self.author = author;
                    let news = match author {
                        Author::Agent => self.news(),
                        Author::Person => None,
                    };
                    let reply = guarded(|| self.carry_out(order));
                    if author == Author::Agent {
                        self.heard = self.project.as_ref().map(Project::current);
                    }
                    answer(match news {
                        Some(news) => reply
                            .map(|reply| reply.prefaced(&news))
                            .map_err(|reason| format!("{news}{reason}")),
                        None => reply,
                    });
                }
                Job::Change { change, answer } => {
                    self.author = Author::Person;
                    answer(guarded(|| self.take_in(change)));
                }
            }
        }
    }

    /// What the person did since the agent last heard of the model.
    fn news(&self) -> Option<String> {
        let (project, heard) = (self.project.as_ref()?, self.heard?);
        let entries = project.history();
        let theirs: Vec<String> = entries
            .iter()
            .filter(|entry| entry.id > heard && entry.author == Author::Person)
            .map(|entry| format!("{} \"{}\"", entry.id, entry.name))
            .collect();
        let current = project.current();
        if theirs.is_empty() && current == heard {
            return None;
        }
        let made = match theirs.is_empty() {
            true => "nothing new".to_owned(),
            false => theirs.join(", "),
        };
        Some(format!(
            "Since your last call the person made {made}; the model is at entry {current}.\n"
        ))
    }

    fn carry_out(&mut self, order: Order) -> Told<Reply> {
        match order {
            Order::Model(order) => self.describe(&order),
            Order::Measure(order) => self.measure(&order),
            Order::View(order) => self.view(&order),
            Order::Check(order) => self.check(order),
            Order::Edit(order) => self.edit(*order),
            Order::Reference(order) => self.hang(order),
            Order::History(order) => self.travel(order),
            Order::New(order) => self.begin(&order),
            Order::Open(order) => self.take(&order),
            Order::Save(order) => self.save(&order),
            Order::Export(order) => self.export(&order),
        }
    }

    pub(crate) fn project(&self) -> Told<&Project> {
        self.project
            .as_ref()
            .ok_or_else(|| "no model is open; start with New or Open".to_owned())
    }

    pub(crate) fn project_mut(&mut self) -> Told<&mut Project> {
        self.project
            .as_mut()
            .ok_or_else(|| "no model is open; start with New or Open".to_owned())
    }

    pub(crate) fn is_modified(&self) -> bool {
        self.project.as_ref().is_some_and(Project::is_modified)
    }

    pub(crate) fn replace(&mut self, project: Project) {
        self.project = Some(project);
        self.heard = None;
        self.findings = None;
        self.show();
    }

    /// Opens a file in place of whatever is open.
    pub(crate) fn turn_to(&mut self, path: &Path) -> Told<()> {
        const NAME: &str = "Opened";
        match &mut self.project {
            Some(project) => {
                project.turn_to(path, NAME, self.author).map_err(words)?;
                self.findings = None;
                self.show();
            }
            None => {
                let project =
                    Project::open(path, NAME, self.author, &self.folder).map_err(words)?;
                self.replace(project);
            }
        }
        Ok(())
    }

    pub(crate) fn document(&self) -> Told<Arc<Document>> {
        self.project().map(|project| Arc::clone(project.document()))
    }

    pub(crate) fn studio(&mut self) -> Told<&mut Studio> {
        if let Opening::Closed(_) = self.studio {
            let waiting = Opening::Failed("the GPU is being opened".to_owned());
            if let Opening::Closed(open) = std::mem::replace(&mut self.studio, waiting) {
                self.studio = match open() {
                    Ok(studio) => Opening::Open(Box::new(studio)),
                    Err(reason) => Opening::Failed(reason),
                };
            }
        }
        match &mut self.studio {
            Opening::Open(studio) => Ok(studio),
            Opening::Failed(reason) => Err(format!("no GPU to draw with: {reason}")),
            Opening::Closed(_) => Err("no GPU to draw with".to_owned()),
        }
    }

    /// Every finding of the shown version, looked for once.
    pub(crate) fn findings(&mut self) -> Told<Vec<Finding>> {
        let document = self.document()?;
        if let Some((known, findings)) = &self.findings
            && Arc::ptr_eq(known, &document)
        {
            return Ok(findings.clone());
        }
        let findings = modeler_check::check(&document, &modeler_check::Asked::default());
        self.findings = Some((document, findings.clone()));
        Ok(findings)
    }

    pub(crate) fn show(&self) {
        let Some(project) = &self.project else {
            return;
        };
        (self.watch)(Shown {
            document: Arc::clone(project.document()),
            path: project.path().map(Path::to_path_buf),
            is_modified: project.is_modified(),
            history: project.history().into(),
            current: project.current(),
        });
    }

    /// Takes a new version of the model in, with its pictures painted. It was made from `sources`.
    pub(crate) fn keep(
        &mut self,
        name: &str,
        document: Document,
        sources: &[&Document],
    ) -> Told<bool> {
        let document = self.finished(sources, document)?;
        let author = self.author;
        let project = self.project_mut()?;
        let references = (**project.references()).clone();
        let is_changed = project
            .change(name, author, document, references)
            .map_err(words)?;
        self.show();
        Ok(is_changed)
    }

    /// Puts a version in the place of the last one. It was made from `before`.
    pub(crate) fn amend(&mut self, name: &str, before: &Document, document: Document) -> Told<()> {
        let document = self.finished(&[before], document)?;
        let author = self.author;
        let project = self.project_mut()?;
        let references = (**project.references()).clone();
        project
            .amend(name, author, document, references)
            .map_err(words)?;
        self.show();
        Ok(())
    }

    /// The document with its finished meshes and pictures made. What was drawn stays where it is on
    /// the surface of the source it comes from.
    fn finished(&mut self, sources: &[&Document], mut document: Document) -> Told<Document> {
        for note in modeler_edit::rebuild(&mut document)? {
            tracing::warn!(%note, "a modifier fell short");
        }
        for source in sources {
            rikka_surface_paint::carry(source, &mut document).map_err(words)?;
        }
        if document.owners().any(|owner| {
            let materials = document.materials_of(&owner);
            materials.is_some_and(|held| held.materials.values().any(|one| one.paint.is_some()))
        }) {
            modeler_edit::bake(&mut document, self.studio()?.compute())?;
        }
        Ok(document)
    }
}
