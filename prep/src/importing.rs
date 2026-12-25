//! The files that are being read into the collection. More can be added while it goes on.
use std::{collections::VecDeque, path::PathBuf};

/// A file, and the playlists that were open when it was chosen.
struct File {
    path: PathBuf,
    lists: Vec<u32>,
}

#[derive(Default)]
pub struct Importing {
    waiting: VecDeque<File>,
    reading: Vec<File>,
    done: usize,
    pub failed: Vec<String>,
    pub added: Vec<u32>,
    /// The player that the files were dropped on.
    pub load_to: Option<usize>,
}

impl Importing {
    /// Adds files that are not in the collection. One that is on its way already is not read again, but
    /// joins the playlist too.
    pub fn add(&mut self, paths: Vec<PathBuf>, list: Option<u32>) {
        for path in paths {
            match self.waiting.iter_mut().chain(&mut self.reading).find(|f| f.path == path) {
                Some(file) => file.lists.extend(list.filter(|l| !file.lists.contains(l))),
                None => self.waiting.push_back(File { path, lists: list.into_iter().collect() }),
            }
        }
    }

    /// The next file to read.
    pub fn next(&mut self) -> Option<PathBuf> {
        let file = self.waiting.pop_front()?;
        let path = file.path.clone();
        self.reading.push(file);
        Some(path)
    }

    /// Takes away a file that has been read, and says which playlists it belongs in.
    pub fn finish(&mut self, path: &PathBuf) -> Vec<u32> {
        let Some(at) = self.reading.iter().position(|f| f.path == *path) else { return Vec::new() };
        self.done += 1;
        self.reading.swap_remove(at).lists
    }

    pub fn reading(&self) -> usize {
        self.reading.len()
    }

    pub fn is_over(&self) -> bool {
        self.waiting.is_empty() && self.reading.is_empty()
    }

    /// How many files have been read, of how many.
    pub fn progress(&self) -> (usize, usize) {
        (self.done, self.done + self.reading.len() + self.waiting.len())
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    fn paths(names: &[&str]) -> Vec<PathBuf> {
        names.iter().map(PathBuf::from).collect()
    }

    #[test]
    fn reads_a_file_once_however_often_it_is_dropped() {
        let mut importing = Importing::default();
        importing.add(paths(&["a", "b"]), None);
        let a = importing.next().unwrap();
        // One is being read and one waits.
        importing.add(paths(&["a", "b", "c"]), None);
        assert_eq!(importing.progress(), (0, 3));
        importing.finish(&a);
        assert_eq!(importing.next(), Some("b".into()));
        assert_eq!(importing.next(), Some("c".into()));
        assert_eq!(importing.next(), None);
        assert!(!importing.is_over());
        importing.finish(&"b".into());
        importing.finish(&"c".into());
        assert!(importing.is_over());
        assert_eq!(importing.progress(), (3, 3));
    }

    #[test]
    fn each_file_joins_the_playlists_it_was_dropped_on() {
        let mut importing = Importing::default();
        importing.add(paths(&["a"]), None);
        importing.add(paths(&["b"]), Some(1));
        while importing.next().is_some() {}
        importing.add(paths(&["a", "b"]), Some(2));
        importing.add(paths(&["b"]), Some(2));
        assert_eq!(importing.finish(&"a".into()), [2]);
        assert_eq!(importing.finish(&"b".into()), [1, 2]);
    }
}
