//! Whether the screen should keep the subject model loaded between runs:
//! how long a second mask takes with the model kept and with it read
//! again, with pauses in which the process's memory can be read from
//! outside (holding the model, then after letting it go); and the same
//! for the click model the picking view uses. They need the models on this
//! machine and a photo, so they run only when asked:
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

/// What the screen's picking holds, as the desktop's host holds it: the
/// click model loaded, the photo seen, clicks of one to three points
/// answered; then the photo let go, then the model. Pauses of 10 s let the
/// process's memory be read from outside at each stage.
#[test]
#[ignore = "needs the click model and a photo; see the module's comment"]
fn keeping_the_click_model() {
    use photogen_app::native::{KeptObjects, answer, see};
    use photogen_app::pick::PickJob;
    use photogen_models::Click;
    use std::sync::Arc;

    let image = Arc::new(photogen_io::load_image(std::env::var("PHOTOGEN_APP_IMAGE").expect("PHOTOGEN_APP_IMAGE").as_ref()).unwrap());
    let start = Instant::now();
    let mark = |what: &str| println!("{:7.1} s  {what}", start.elapsed().as_secs_f64());
    let pause = || std::thread::sleep(Duration::from_secs(10));
    mark("photo read; 10 s with nothing held");
    pause();

    let kept = KeptObjects::default();
    let job = PickJob { ticket: 1, image: image.clone(), crop: None };
    let started = Instant::now();
    assert!(see(&job, &kept, &unwatched).unwrap());
    mark(&format!("model loaded and the photo seen in {:.2} s; 10 s", started.elapsed().as_secs_f64()));
    pause();
    for clicks in [vec![Click::on(0.594, 0.508)], vec![Click::on(0.105, 0.6), Click::not(0.594, 0.508)], vec![Click::on(0.594, 0.508), Click::on(0.5, 0.6), Click::not(0.1, 0.6)]] {
        for _ in 0..2 {
            let started = Instant::now();
            let answer = answer(1, &clicks, None, &kept).unwrap();
            mark(&format!("{} clicks answered in {:.3} s, {} guesses", clicks.len(), started.elapsed().as_secs_f64(), answer.guesses.len()));
        }
    }
    mark("clicks answered; 10 s holding the model and the photo seen");
    pause();
    // Seen again: kept, so at once.
    let started = Instant::now();
    assert!(!see(&PickJob { ticket: 2, ..job.clone() }, &kept, &unwatched).unwrap());
    mark(&format!("the same photo again in {:.4} s", started.elapsed().as_secs_f64()));
    // Another crop: seen again with the model kept.
    let started = Instant::now();
    assert!(see(&PickJob { ticket: 3, crop: Some([0.3, 0.2, 0.9, 0.85]), ..job.clone() }, &kept, &unwatched).unwrap());
    mark(&format!("a new crop seen in {:.2} s", started.elapsed().as_secs_f64()));
    drop(image);
    drop(job);
    mark("the photo let go; 10 s holding the model and the crop seen");
    pause();
    drop(kept);
    mark("the model let go; 10 s with nothing held");
    pause();
    mark("done");
}
