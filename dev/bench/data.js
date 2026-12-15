window.BENCHMARK_DATA = {
  "lastUpdate": 1797308568120,
  "repoUrl": "https://github.com/xbmlz/dcm4rs",
  "entries": {
    "Benchmark": [
      {
        "commit": {
          "author": {
            "email": "997909544@qq.com",
            "name": "xchen",
            "username": "xbmlz"
          },
          "committer": {
            "email": "noreply@github.com",
            "name": "GitHub",
            "username": "web-flow"
          },
          "distinct": true,
          "id": "abd1f57083b72e27f3fd4e427f06f55701f42bec",
          "message": "Record the sr feature and the lookup speedups in the changelog (#75)\n\nThe sr feature changes how downstream code enables the dictionaries, so the entry is marked breaking and says what to add to Cargo.toml. The lookup speedups and the Bench workflow are recorded with their measured numbers.\n\nCo-authored-by: Claude Fable 5.2 <noreply@anthropic.com>",
          "timestamp": "2026-12-15T09:20:24+08:00",
          "tree_id": "b964088bdfe190d5a95ffb49780c2dcffed12351",
          "url": "https://github.com/xbmlz/dcm4rs/commit/abd1f57083b72e27f3fd4e427f06f55701f42bec"
        },
        "date": 1797300216430,
        "tool": "cargo",
        "benches": [
          {
            "name": "sr/code",
            "value": 608,
            "range": "± 6",
            "unit": "ns/iter"
          },
          {
            "name": "sr/code_unknown",
            "value": 604,
            "range": "± 9",
            "unit": "ns/iter"
          },
          {
            "name": "sr/context_group",
            "value": 8,
            "range": "± 0",
            "unit": "ns/iter"
          },
          {
            "name": "sr/context_group_code",
            "value": 54,
            "range": "± 0",
            "unit": "ns/iter"
          },
          {
            "name": "sr/schemes",
            "value": 3,
            "range": "± 0",
            "unit": "ns/iter"
          },
          {
            "name": "sr/keywords",
            "value": 18,
            "range": "± 0",
            "unit": "ns/iter"
          },
          {
            "name": "sr/snomed_rt_to_ct",
            "value": 90,
            "range": "± 0",
            "unit": "ns/iter"
          },
          {
            "name": "fileset/records_10",
            "value": 39236,
            "range": "± 5666",
            "unit": "ns/iter"
          },
          {
            "name": "fileset/records_100",
            "value": 933910,
            "range": "± 17213",
            "unit": "ns/iter"
          }
        ]
      },
      {
        "commit": {
          "author": {
            "email": "997909544@qq.com",
            "name": "xchen",
            "username": "xbmlz"
          },
          "committer": {
            "email": "noreply@github.com",
            "name": "GitHub",
            "username": "web-flow"
          },
          "distinct": true,
          "id": "3137e0f94c566a77b2760bf4325e968ce5c09f05",
          "message": "Link the benchmark charts from the READMEs (#76)\n\n* Link the benchmark charts from the READMEs\n\nThe CI benchmark history is charted on GitHub Pages, but nothing pointed at it. The root README and the crate README now link https://xbmlz.github.io/dcm4rs/dev/bench/ and show how to run the benchmarks locally; the Pages root is an index that links the dashboard.\n\nCo-Authored-By: Claude Fable 5.2 <noreply@anthropic.com>\n\n* Clear stale criterion data before the benchmark run\n\nThe build cache keeps target/criterion between runs, and an interrupted run leaves 'new' data without the 'base' it is compared with, so criterion reports a missing sample.json and the job fails. Each run is an independent sample, so the workflow clears the directory first.\n\nCo-Authored-By: Claude Fable 5.2 <noreply@anthropic.com>\n\n* Set the benchmark alert threshold to suit nanosecond-scale measurements\n\nsr/schemes reads a cached slice in about 3 ns, dominated by timer overhead, and the bencher output rounds to whole nanoseconds, so 3 ns against 6 ns is a factor of two of noise and tripped the 150% threshold. The gate now alerts at 250%, which still catches the order-of-magnitude regressions it exists for: an uncached walk is 103 us against 4.7 ns.\n\nCo-Authored-By: Claude Fable 5.2 <noreply@anthropic.com>\n\n---------\n\nCo-authored-by: Claude Fable 5.2 <noreply@anthropic.com>",
          "timestamp": "2026-12-15T11:35:18+08:00",
          "tree_id": "04b206bd2cac1b3ae52a15e354a23fad7301d473",
          "url": "https://github.com/xbmlz/dcm4rs/commit/3137e0f94c566a77b2760bf4325e968ce5c09f05"
        },
        "date": 1797305837347,
        "tool": "cargo",
        "benches": [
          {
            "name": "sr/code",
            "value": 608,
            "range": "± 11",
            "unit": "ns/iter"
          },
          {
            "name": "sr/code_unknown",
            "value": 593,
            "range": "± 10",
            "unit": "ns/iter"
          },
          {
            "name": "sr/context_group",
            "value": 8,
            "range": "± 0",
            "unit": "ns/iter"
          },
          {
            "name": "sr/context_group_code",
            "value": 55,
            "range": "± 1",
            "unit": "ns/iter"
          },
          {
            "name": "sr/schemes",
            "value": 3,
            "range": "± 0",
            "unit": "ns/iter"
          },
          {
            "name": "sr/keywords",
            "value": 17,
            "range": "± 0",
            "unit": "ns/iter"
          },
          {
            "name": "sr/snomed_rt_to_ct",
            "value": 88,
            "range": "± 4",
            "unit": "ns/iter"
          },
          {
            "name": "fileset/records_10",
            "value": 36903,
            "range": "± 996",
            "unit": "ns/iter"
          },
          {
            "name": "fileset/records_100",
            "value": 892487,
            "range": "± 18857",
            "unit": "ns/iter"
          }
        ]
      },
      {
        "commit": {
          "author": {
            "email": "997909544@qq.com",
            "name": "xchen",
            "username": "xbmlz"
          },
          "committer": {
            "email": "noreply@github.com",
            "name": "GitHub",
            "username": "web-flow"
          },
          "distinct": true,
          "id": "4da9d0dc654726fb2a305256d16fac6c207e9e29",
          "message": "Prepare the 0.6.0 release (#77)\n\nBumps the workspace to 0.6.0 and dates the changelog. The minor bump is required: the SR dictionaries moved behind the non-default `sr` feature, so code that used dcm4rs::sr or dcm4rs::Code must enable the feature. The README install snippets move to 0.6.\n\nCo-authored-by: Claude Fable 5.2 <noreply@anthropic.com>",
          "timestamp": "2026-12-15T12:20:25+08:00",
          "tree_id": "d09f9cca6771655d03ae236f496568a215930b9a",
          "url": "https://github.com/xbmlz/dcm4rs/commit/4da9d0dc654726fb2a305256d16fac6c207e9e29"
        },
        "date": 1797308567419,
        "tool": "cargo",
        "benches": [
          {
            "name": "sr/code",
            "value": 615,
            "range": "± 5",
            "unit": "ns/iter"
          },
          {
            "name": "sr/code_unknown",
            "value": 656,
            "range": "± 1",
            "unit": "ns/iter"
          },
          {
            "name": "sr/context_group",
            "value": 10,
            "range": "± 0",
            "unit": "ns/iter"
          },
          {
            "name": "sr/context_group_code",
            "value": 79,
            "range": "± 1",
            "unit": "ns/iter"
          },
          {
            "name": "sr/schemes",
            "value": 6,
            "range": "± 0",
            "unit": "ns/iter"
          },
          {
            "name": "sr/keywords",
            "value": 38,
            "range": "± 0",
            "unit": "ns/iter"
          },
          {
            "name": "sr/snomed_rt_to_ct",
            "value": 117,
            "range": "± 0",
            "unit": "ns/iter"
          },
          {
            "name": "fileset/records_10",
            "value": 57513,
            "range": "± 6661",
            "unit": "ns/iter"
          },
          {
            "name": "fileset/records_100",
            "value": 1464508,
            "range": "± 29805",
            "unit": "ns/iter"
          }
        ]
      }
    ]
  }
}