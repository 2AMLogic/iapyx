- The workbench's four presets are kept once, as files under
  `site/presets/`. The site fetches them and the `iapyx-wasm` tests compile
  them, so the tests now check the demos a visitor runs; before, they checked
  copies of the preset text that had drifted from the shipped ones.
