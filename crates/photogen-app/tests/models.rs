//! Whether the screen should keep the subject model loaded between runs:
//! how long a second mask takes with the model kept and with it read
//! again, with pauses in which the process's memory can be read from
//! outside (holding the model, then after letting it go). It needs the
//! model on this machine and a photo, so it runs only when asked:
//!
//! ```sh
//! PHOTOGEN_APP_IMAGE=photo.jpg cargo test --release -p photogen-app --test models -- --ignored --nocapture
//! ```

use std::time::{Duration, Instant};

use photogen_models::{SUBJECT, Subject, fetch, subject, unwatched};

#[test]
#[ignore = "needs the subject model and a photo; see the module's comment"]
fn keeping_the_subject_model_loaded() {
    let image = photogen_io::load_image(std::env::var("PHOTOGEN_APP_IMAGE").expect("PHOTOGEN_APP_IMAGE").as_ref()).unwrap();
    let path = fetch::ensure(&SUBJECT, &fetch::models_dir().unwrap(), &unwatched).unwrap();
    let start = Instant::now();
    let mark = |what: &str| println!("{:7.1} s  {what}", start.elapsed().as_secs_f64());
    let pause = || std::thread::sleep(Duration::from_secs(10));

    mark("loading and finding, the model kept");
    let model = Subject::load(&path, &unwatched).unwrap();
    let first = model.find(&image, &unwatched).unwrap();
    mark("found; holding the model for 10 s");
    pause();
    mark("finding again with the model kept");
    let started = Instant::now();
    let again = model.find(&image, &unwatched).unwrap();
    let kept = started.elapsed();
    mark("found; letting the model go, 10 s");
    drop(model);
    pause();
    mark("finding again with the model read afresh");
    let started = Instant::now();
    let fresh = subject(&image, &path, &unwatched).unwrap();
    let afresh = started.elapsed();
    mark("found; 10 s with nothing held");
    pause();
    mark("done");
    println!("second mask: {:.1} s with the model kept, {:.1} s read afresh", kept.as_secs_f64(), afresh.as_secs_f64());
    assert_eq!(first, again);
    assert_eq!(first, fresh);
}
