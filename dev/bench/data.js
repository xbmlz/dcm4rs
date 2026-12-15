window.BENCHMARK_DATA = {
  "lastUpdate": 1797300217010,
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
      }
    ]
  }
}