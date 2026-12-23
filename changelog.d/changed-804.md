- A change not yet released is recorded as a file of its own under
  `changelog.d/`, named for its kind and its issue, where it was a bullet
  under `## [Unreleased]` of `CHANGELOG.md`: two pull requests that each
  record a change no longer write to the same lines. `## [Unreleased]` stays
  empty between releases, and `scripts/collect-changelog.sh` collects the
  files into the section of a release when it is cut.
