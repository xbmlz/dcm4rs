window.BENCHMARK_DATA = {
  "lastUpdate": 1798680873557,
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
          "id": "96cde9a53e3149bc0d9dabefb99d5e074dc667b0",
          "message": "Add comparison benchmarks against pydicom, fo-dicom and dcm4che (#78)\n\nThe existing benchmarks compare dcm4rs with itself, which guards against regressions but says nothing about where the library stands next to the other implementations. compare/ runs the same three inputs through dcm4rs, pydicom, fo-dicom and dcm4che on the same machine and reports parse, element-access and write timings.\n\n- compare/rust generates the inputs with dcm4rs (small, std, deep with a 200-item sequence three levels deep) and benchmarks dcm4rs on them.\n\n- compare/pydicom, compare/dcm4che (Java) and compare/fodicom take the same inputs, with the same operations, after one warm-up run; each reports median, p95 and every run.\n\n- compare/run.py runs whichever toolchains are present, skips the rest with a reason, writes results.json and prints a Markdown table.\n\n- .github/workflows/compare.yml runs it nightly and on demand, resolving the dcm4che version from Maven Central rather than pinning one, and stores the result on gh-pages next to the regression charts.\n\nThe compare crate is excluded from the workspace so it does not affect the library's build. Locally, dcm4rs parse is 0.12-1.54 ms and pydicom 2.69-4.04 ms on the three inputs; dcm4che and fo-dicom need toolchains this machine lacks, so CI verifies them.\n\nCo-authored-by: Claude Fable 5.2 <noreply@anthropic.com>",
          "timestamp": "2026-12-15T14:02:18+08:00",
          "tree_id": "92925be3707cef3dded2b882f09e532878e726c8",
          "url": "https://github.com/xbmlz/dcm4rs/commit/96cde9a53e3149bc0d9dabefb99d5e074dc667b0"
        },
        "date": 1797314686873,
        "tool": "cargo",
        "benches": [
          {
            "name": "sr/code",
            "value": 678,
            "range": "± 6",
            "unit": "ns/iter"
          },
          {
            "name": "sr/code_unknown",
            "value": 680,
            "range": "± 2",
            "unit": "ns/iter"
          },
          {
            "name": "sr/context_group",
            "value": 6,
            "range": "± 0",
            "unit": "ns/iter"
          },
          {
            "name": "sr/context_group_code",
            "value": 84,
            "range": "± 2",
            "unit": "ns/iter"
          },
          {
            "name": "sr/schemes",
            "value": 5,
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
            "value": 93,
            "range": "± 0",
            "unit": "ns/iter"
          },
          {
            "name": "fileset/records_10",
            "value": 40849,
            "range": "± 5195",
            "unit": "ns/iter"
          },
          {
            "name": "fileset/records_100",
            "value": 997284,
            "range": "± 7645",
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
          "id": "c1ba1796b54ee8422ae3bb7bc035b50517f3777c",
          "message": "Speed up writing and compare against DCMTK and GDCM (#79)\n\n* Fix the comparison workflow and the dcm4che runner\n\nThe first manual run of the compare workflow failed twice, both found by running it:\n\n- dcm4che publishes to its own Nexus, not Maven Central, so the metadata URL 404'd. The workflow now takes dcm4che-core from https://maven.dcm4che.org, slf4j from Maven Central, and resolves the release from the metadata instead of pinning one.\n\n- The Java runner used APIs that dcm4che 5.36 does not have: DicomInputStream.readDicomObject() is readDataset(), DicomOutputStream takes (OutputStream, String transferSyntax), and writeDataset takes the file meta first and the data set second, which the error '(0008,0016) does not belong to group (0002,eeee)' makes plain.\n\n- The workflow never compiled the Java runner, and run.py joins the classpath with ':' which is wrong on Windows. Both are fixed: javac runs in the workflow, and run.py joins with os.pathsep.\n\n* Resolve ambiguous VRs at write time instead of cloning the data set\n\n`DataSet::write` cloned the whole data set up front so the clone could be\nrewritten with corrected VRs before encoding. On a 512x512 image that copy\ndominated the write and moved it slower than dcm4che.\n\nThe context the corrections need (bit depth, pixel representation, LUT\ndescriptor) is now threaded through the recursion instead, and the VR is\nresolved per element exactly when it is encoded. Encoding a data set no\nlonger copies it: writes went from 0.68 ms to 0.13 ms on a 524 KB image.\n\nCo-Authored-By: Claude Fable 5.2 <noreply@anthropic.com>\n\n* Compare against DCMTK and GDCM, and write to a file everywhere\n\nThe fo-dicom runner was written without a .NET SDK to check it against, so\nit never ran; it goes away rather than staying unverified. DCMTK and GDCM\njoin the comparison with the same three cases and three operations.\n\nThe write operation now saves to a file for every implementation, not into\na buffer, which is what the C++ libraries' writers actually expose and what\na caller does. The workflow installs both libraries, compiles the runners,\nand derives the include paths from the installed packages so a different\ndistribution layout fails loudly instead of producing a skipped runner.\n\nThe job summary is now printed from the stored result instead of running\nthe whole comparison a second time.\n\nCo-Authored-By: Claude Fable 5.2 <noreply@anthropic.com>\n\n* Report the C++ library version from the package, not a missing header\n\nThe first CI run of the new runners failed on the version include: Ubuntu's\nlibdcmtk-dev does not install dcmtk/ofstd/ofversion.h, because DCMTK\ngenerates it in the build tree. The runner now takes the version from\nRUNNER_PACKAGE_VERSION, which the workflow fills in from dpkg, so the\nreported version is the package actually compiled against.\n\nCo-Authored-By: Claude Fable 5.2 <noreply@anthropic.com>\n\n* Link GDCM explicitly instead of relying on transitive DSOs\n\nGDCM keeps the data set and reader code in libgdcmDSED, libgdcmIOD and\nlibgdcmDICT rather than one library, and current ld refuses to resolve\nReader::~Reader through libgdcmMSFF's own dependencies (\"DSO missing from\ncommand line\"). The runner is now linked against every library the package\nprovides, discovered with dpkg rather than guessed.\n\nCo-Authored-By: Claude Fable 5.2 <noreply@anthropic.com>\n\n* Strip the .so suffix when turning GDCM libraries into link flags\n\nThe sed that builds -l flags captured the suffix along with the library\nname, so the link line asked for -lgdcmCommon.so and friends. The capture\ngroup now stops before .so.\n\nCo-Authored-By: Claude Fable 5.2 <noreply@anthropic.com>\n\n* Encode a file into one buffer instead of three\n\nWriting a file copied the data set three times: byte values were cloned out\nof the data set before being padded and appended, `DicomFile::write` then\nencoded the data set into a `Vec` of its own and appended that to the file\nbuffer, and both buffers grew from an empty `Vec` by doubling, so a 524 KB\nimage paid for roughly a megabyte of reallocation copying as well.\n\nByte values are now written straight into the output, `DicomFile::write`\nencodes the data set into the same buffer as the preamble and file meta,\nand the buffer is sized from an up-front estimate of the data set, so it no\nlonger grows. The deflated transfer syntax still encodes the data set on\nits own first, because it compresses the whole block at once.\n\nCo-Authored-By: Claude Fable 5.2 <noreply@anthropic.com>\n\n* Record the write path changes in the changelog\n\nCo-Authored-By: Claude Fable 5.2 <noreply@anthropic.com>\n\n* Apply rustfmt to the buffer sizing line\n\nCo-Authored-By: Claude Fable 5.2 <noreply@anthropic.com>\n\n* Speed up nested sequence parsing and add a walk operation to the comparison\n\nThe deep parse case was losing to pydicom because pydicom keeps sequence\nelements as RawDataElement and does not touch the nested items during\ndcmread. A `walk` operation now counts every nested sequence item on a\nparsed dataset in all five runners, so parse + walk is the comparable\nfigure for \"read and use the file\".\n\nThe per-item parsing costs are also trimmed: VR codes are decoded from\ntheir two bytes instead of allocating an uppercased String and scanning\nevery VR, elements go through a single BTreeMap entry lookup instead of a\ncontains + insert pair, and a sequence item no longer clones the private\ncreator map when it is empty.\n\nCo-Authored-By: Claude Fable 5.2 <noreply@anthropic.com>\n\n* Use DCMTK's single-argument getElement in the walk helper\n\nDcmItem::getElement takes only the index and returns the element (or\nnullptr); there is no (element, index) overload in 3.6.9.\n\nCo-Authored-By: Claude Fable 5.2 <noreply@anthropic.com>\n\n* Record the nested parsing speedup and the walk operation in the changelog\n\nCo-Authored-By: Claude Fable 5.2 <noreply@anthropic.com>\n\n---------\n\nCo-authored-by: Claude Fable 5.2 <noreply@anthropic.com>",
          "timestamp": "2026-12-17T00:14:09+08:00",
          "tree_id": "02ebc568a699b6bfef40fee7576dde89cc187631",
          "url": "https://github.com/xbmlz/dcm4rs/commit/c1ba1796b54ee8422ae3bb7bc035b50517f3777c"
        },
        "date": 1797437788197,
        "tool": "cargo",
        "benches": [
          {
            "name": "sr/code",
            "value": 621,
            "range": "± 12",
            "unit": "ns/iter"
          },
          {
            "name": "sr/code_unknown",
            "value": 636,
            "range": "± 27",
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
            "range": "± 0",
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
            "value": 111,
            "range": "± 0",
            "unit": "ns/iter"
          },
          {
            "name": "fileset/records_10",
            "value": 58471,
            "range": "± 3980",
            "unit": "ns/iter"
          },
          {
            "name": "fileset/records_100",
            "value": 1471105,
            "range": "± 23189",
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
          "id": "ed043544bc60a314046734b47117f8bb54a827b2",
          "message": "Make DCMTK read every element value during parse (#80)\n\nDCMTK's loadFile skips element values longer than maxReadLength, 4096\nbytes by default, and reads them on first access instead. The std and\ndeep inputs carry a 524 KB Pixel Data element, so DCMTK was not reading\nit while the other implementations were, which made its parse timings\nlook smaller than the work they actually did. Pass the largest\nmaxReadLength so DCMTK reads the whole data set.\n\nCo-authored-by: Claude Fable 5.2 <noreply@anthropic.com>",
          "timestamp": "2026-12-17T00:31:36+08:00",
          "tree_id": "2f050c555cc914283c3f91ec7e97e69b07527047",
          "url": "https://github.com/xbmlz/dcm4rs/commit/ed043544bc60a314046734b47117f8bb54a827b2"
        },
        "date": 1797438852033,
        "tool": "cargo",
        "benches": [
          {
            "name": "sr/code",
            "value": 693,
            "range": "± 3",
            "unit": "ns/iter"
          },
          {
            "name": "sr/code_unknown",
            "value": 692,
            "range": "± 2",
            "unit": "ns/iter"
          },
          {
            "name": "sr/context_group",
            "value": 7,
            "range": "± 0",
            "unit": "ns/iter"
          },
          {
            "name": "sr/context_group_code",
            "value": 73,
            "range": "± 1",
            "unit": "ns/iter"
          },
          {
            "name": "sr/schemes",
            "value": 5,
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
            "value": 95,
            "range": "± 0",
            "unit": "ns/iter"
          },
          {
            "name": "fileset/records_10",
            "value": 40892,
            "range": "± 1374",
            "unit": "ns/iter"
          },
          {
            "name": "fileset/records_100",
            "value": 1016875,
            "range": "± 16890",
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
          "id": "06cff764d4ae0a0b2c78e75ea4d4bae6bd41d308",
          "message": "Share the file read buffer with large element values (#81)\n\n* Share the file read buffer with large element values\n\n`DicomFile::read_file` read the whole file into a `Vec<u8>` and then copied\nevery element value out of it with `to_vec()`. On a 512x512 image that meant\ntwo 524 KB allocations alive at once, so every iteration paid for a fresh\nmmap and 128 page faults for the copy on top of reading the file.\n\n`Value` now has an internal `Shared(Arc<Vec<u8>>, Range<usize>)` variant, so\nan owned-buffer read points element values directly into the buffer it read,\nand `as_bytes_mut` detaches an element only when it is actually mutated.\n`Value::PartialEq` compares owned and shared byte values by content, so a\nfile read from disk still equals one read from memory.\n\nCo-Authored-By: the model 5.2 <noreply@anthropic.com>\n\n* Test shared values through every public consumer\n\nCo-Authored-By: the model 5.2 <noreply@anthropic.com>\n\n---------\n\nCo-authored-by: the model 5.2 <noreply@anthropic.com>",
          "timestamp": "2026-12-30T17:19:51+08:00",
          "tree_id": "8fec1f9b017bd8eddb9946c8cf048d52a040297a",
          "url": "https://github.com/xbmlz/dcm4rs/commit/06cff764d4ae0a0b2c78e75ea4d4bae6bd41d308"
        },
        "date": 1798622538340,
        "tool": "cargo",
        "benches": [
          {
            "name": "sr/code",
            "value": 590,
            "range": "± 14",
            "unit": "ns/iter"
          },
          {
            "name": "sr/code_unknown",
            "value": 587,
            "range": "± 16",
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
            "value": 53,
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
            "value": 17,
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
            "value": 37296,
            "range": "± 2846",
            "unit": "ns/iter"
          },
          {
            "name": "fileset/records_100",
            "value": 922322,
            "range": "± 46086",
            "unit": "ns/iter"
          }
        ]
      },
      {
        "commit": {
          "author": {
            "email": "997909544@qq.com",
            "name": "chenxc",
            "username": "xbmlz"
          },
          "committer": {
            "email": "997909544@qq.com",
            "name": "chenxc",
            "username": "xbmlz"
          },
          "distinct": true,
          "id": "c5583941c0bb5244450dd5f53bfe147f2b8a09c6",
          "message": "Record the DCMTK comparison fix in the changelog\n\nCo-Authored-By: the model 5.2 <noreply@anthropic.com>",
          "timestamp": "2026-12-30T17:59:38+08:00",
          "tree_id": "5e44da0482ecdb59cc7fd2354217ae45f39baec1",
          "url": "https://github.com/xbmlz/dcm4rs/commit/c5583941c0bb5244450dd5f53bfe147f2b8a09c6"
        },
        "date": 1798624921311,
        "tool": "cargo",
        "benches": [
          {
            "name": "sr/code",
            "value": 597,
            "range": "± 7",
            "unit": "ns/iter"
          },
          {
            "name": "sr/code_unknown",
            "value": 623,
            "range": "± 4",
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
            "value": 78,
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
            "value": 37,
            "range": "± 2",
            "unit": "ns/iter"
          },
          {
            "name": "sr/snomed_rt_to_ct",
            "value": 113,
            "range": "± 0",
            "unit": "ns/iter"
          },
          {
            "name": "fileset/records_10",
            "value": 56872,
            "range": "± 3178",
            "unit": "ns/iter"
          },
          {
            "name": "fileset/records_100",
            "value": 1462149,
            "range": "± 24126",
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
          "id": "a273a600b4978e138d32b447f03586dd7cc1c765",
          "message": "Add a directory-backed, ready-to-use DICOM SCP (#82)\n\n* Add a directory-backed, ready-to-use DICOM SCP\n\n`DirectoryArchive` implements `ScpHandler` on top of a directory of Part 10\nfiles: C-STORE writes each instance atomically as `<sop_instance_uid>.dcm`,\nand C-FIND (Patient Root / Study Root), C-GET, C-MOVE and Storage Commitment\nanswer from the indexed files. Existing .dcm files are indexed on startup.\nThe `dcm4rs-scp` binary starts it from the command line.\n\n`Scp::serve` accepts associations concurrently, which C-MOVE needs because\nthe provider opens a second association to the move destination while the\noriginal C-MOVE association is still active.\n\nCo-Authored-By: Claude Fable 5.2 <noreply@anthropic.com>\n\n* Remove needless borrows flagged by Clippy on Linux\n\nCo-Authored-By: Claude Fable 5.2 <noreply@anthropic.com>\n\n* Cover archive error paths and CLI argument parsing\n\nCo-Authored-By: Claude Fable 5.2 <noreply@anthropic.com>\n\n---------\n\nCo-authored-by: Claude Fable 5.2 <noreply@anthropic.com>",
          "timestamp": "2026-12-30T18:49:06+08:00",
          "tree_id": "60a315f08ae4e3e60de2e72a2b521dec74f3574c",
          "url": "https://github.com/xbmlz/dcm4rs/commit/a273a600b4978e138d32b447f03586dd7cc1c765"
        },
        "date": 1798627876173,
        "tool": "cargo",
        "benches": [
          {
            "name": "sr/code",
            "value": 589,
            "range": "± 12",
            "unit": "ns/iter"
          },
          {
            "name": "sr/code_unknown",
            "value": 570,
            "range": "± 11",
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
            "value": 53,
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
            "value": 16,
            "range": "± 0",
            "unit": "ns/iter"
          },
          {
            "name": "sr/snomed_rt_to_ct",
            "value": 87,
            "range": "± 1",
            "unit": "ns/iter"
          },
          {
            "name": "fileset/records_10",
            "value": 35255,
            "range": "± 2610",
            "unit": "ns/iter"
          },
          {
            "name": "fileset/records_100",
            "value": 864460,
            "range": "± 10353",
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
          "id": "30df53de0a43adfc44a7e2bffd14a26959d924e7",
          "message": "Generate PS3.6 SOP Class and Transfer Syntax constants (#83)\n\n`dcm4rs_net::sop_class` exposes constants for all 306 PS3.6 SOP Classes and all\ntransfer syntaxes, generated from the registry in `dcm4rs::uid`, so applications\nimplementing `ScpHandler` no longer need to write raw UID strings. Also make\n`SUPPORTED_TRANSFER_SYNTAXES` public.\n\nWhile wiring this up, fix `dimse::VERIFICATION_SOP_CLASS`: it was\n`1.2.840.10008.5.1.4.1.1.1` (Computed Radiography Image Storage) instead of the\nPS3.6 Verification SOP Class `1.2.840.10008.1.1`. Associations between two\ndcm4rs-net peers worked because both sides used the same wrong UID, but C-ECHO\nwith other DICOM implementations failed.\n\nCo-authored-by: Claude Fable 5.2 <noreply@anthropic.com>",
          "timestamp": "2026-12-30T23:07:24+08:00",
          "tree_id": "e6e2bf5b60494c1c67ddcac2e08446f15726ecd0",
          "url": "https://github.com/xbmlz/dcm4rs/commit/30df53de0a43adfc44a7e2bffd14a26959d924e7"
        },
        "date": 1798643382751,
        "tool": "cargo",
        "benches": [
          {
            "name": "sr/code",
            "value": 704,
            "range": "± 10",
            "unit": "ns/iter"
          },
          {
            "name": "sr/code_unknown",
            "value": 692,
            "range": "± 23",
            "unit": "ns/iter"
          },
          {
            "name": "sr/context_group",
            "value": 7,
            "range": "± 0",
            "unit": "ns/iter"
          },
          {
            "name": "sr/context_group_code",
            "value": 82,
            "range": "± 1",
            "unit": "ns/iter"
          },
          {
            "name": "sr/schemes",
            "value": 5,
            "range": "± 0",
            "unit": "ns/iter"
          },
          {
            "name": "sr/keywords",
            "value": 19,
            "range": "± 0",
            "unit": "ns/iter"
          },
          {
            "name": "sr/snomed_rt_to_ct",
            "value": 104,
            "range": "± 2",
            "unit": "ns/iter"
          },
          {
            "name": "fileset/records_10",
            "value": 43447,
            "range": "± 1239",
            "unit": "ns/iter"
          },
          {
            "name": "fileset/records_100",
            "value": 1112651,
            "range": "± 21262",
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
          "id": "07687765e41932c4e8f776e47c6585a03b00e909",
          "message": "Move PS3.6 UID constants into dcm4rs::uid (#84)\n\n`dcm4rs_net::sop_class` was misnamed: the module held both SOP Class and\nTransfer Syntax constants, and those constants belong to the PS3.6 registry\nthat `dcm4rs::uid` already owns. Generate `dcm4rs::uid::constants` from that\nregistry and re-export the module as `dcm4rs_net::uid`, so both paths point to\nthe same definitions. `SUPPORTED_TRANSFER_SYNTAXES` is a capability of the\nnetwork crate rather than a registry entry, so it stays at `dcm4rs_net`'s root.\n\nCo-authored-by: Claude Fable 5.2 <noreply@anthropic.com>",
          "timestamp": "2026-12-30T23:58:38+08:00",
          "tree_id": "33c2c5ad8f8730b8f4421de5b627f33476aade93",
          "url": "https://github.com/xbmlz/dcm4rs/commit/07687765e41932c4e8f776e47c6585a03b00e909"
        },
        "date": 1798646462769,
        "tool": "cargo",
        "benches": [
          {
            "name": "sr/code",
            "value": 642,
            "range": "± 5",
            "unit": "ns/iter"
          },
          {
            "name": "sr/code_unknown",
            "value": 635,
            "range": "± 1",
            "unit": "ns/iter"
          },
          {
            "name": "sr/context_group",
            "value": 6,
            "range": "± 0",
            "unit": "ns/iter"
          },
          {
            "name": "sr/context_group_code",
            "value": 75,
            "range": "± 0",
            "unit": "ns/iter"
          },
          {
            "name": "sr/schemes",
            "value": 5,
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
            "value": 95,
            "range": "± 0",
            "unit": "ns/iter"
          },
          {
            "name": "fileset/records_10",
            "value": 40280,
            "range": "± 1676",
            "unit": "ns/iter"
          },
          {
            "name": "fileset/records_100",
            "value": 1017345,
            "range": "± 13399",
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
          "id": "4c83c9ede37a7a2bd0450b258678e320fc8e8bfa",
          "message": "Add runnable SCU and SCP examples to dcm4rs-net (#85)\n\nCover the common DIMSE operations with standalone programs that print usage\nwhen run without arguments: scp_directory, scp_store, scu_echo, scu_store,\nscu_find, scu_get, scu_move, scu_worklist, scu_storage_commitment and\nscu_cancel_find. Document them in the package README and CHANGELOG.\n\nCo-authored-by: Claude Fable 5.2 <noreply@anthropic.com>",
          "timestamp": "2026-12-31T00:17:28+08:00",
          "tree_id": "533976d8d8ca97e18cb2d214f01c42a9f32d8635",
          "url": "https://github.com/xbmlz/dcm4rs/commit/4c83c9ede37a7a2bd0450b258678e320fc8e8bfa"
        },
        "date": 1798647593451,
        "tool": "cargo",
        "benches": [
          {
            "name": "sr/code",
            "value": 593,
            "range": "± 7",
            "unit": "ns/iter"
          },
          {
            "name": "sr/code_unknown",
            "value": 622,
            "range": "± 6",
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
            "value": 78,
            "range": "± 0",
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
            "value": 37,
            "range": "± 0",
            "unit": "ns/iter"
          },
          {
            "name": "sr/snomed_rt_to_ct",
            "value": 113,
            "range": "± 0",
            "unit": "ns/iter"
          },
          {
            "name": "fileset/records_10",
            "value": 57485,
            "range": "± 813",
            "unit": "ns/iter"
          },
          {
            "name": "fileset/records_100",
            "value": 1496511,
            "range": "± 24563",
            "unit": "ns/iter"
          }
        ]
      },
      {
        "commit": {
          "author": {
            "email": "997909544@qq.com",
            "name": "chenxc",
            "username": "xbmlz"
          },
          "committer": {
            "email": "997909544@qq.com",
            "name": "chenxc",
            "username": "xbmlz"
          },
          "distinct": true,
          "id": "f91fccbb398f1fe47a834488032f54e5ba0edd81",
          "message": "Update the work-in-progress note for the completed network layer\n\nCo-Authored-By: Claude Fable 5.2 <noreply@anthropic.com>",
          "timestamp": "2026-12-31T09:09:18+08:00",
          "tree_id": "59c82881ac707f68432b7d2c45ecd207210c3906",
          "url": "https://github.com/xbmlz/dcm4rs/commit/f91fccbb398f1fe47a834488032f54e5ba0edd81"
        },
        "date": 1798679497865,
        "tool": "cargo",
        "benches": [
          {
            "name": "sr/code",
            "value": 620,
            "range": "± 5",
            "unit": "ns/iter"
          },
          {
            "name": "sr/code_unknown",
            "value": 619,
            "range": "± 16",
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
            "value": 57,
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
            "value": 93,
            "range": "± 0",
            "unit": "ns/iter"
          },
          {
            "name": "fileset/records_10",
            "value": 39847,
            "range": "± 1224",
            "unit": "ns/iter"
          },
          {
            "name": "fileset/records_100",
            "value": 984291,
            "range": "± 32544",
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
          "id": "73494bc33a11c0d1a1ed5ad428136f1a4d753fd2",
          "message": "Implement PS3.4 C-FIND matching and add async/TLS examples (#86)\n\n`DirectoryArchive` now matches date/time ranges (`A-B`, `A-`, `-B` for DA,\nTM, DT), Person Name components (`^`-separated) and multi-valued (`\\`)\nattributes per PS3.4 C.2.2.2, in addition to `*`/`?` wildcards.\n\nAdd `async_scu`, `async_scp` and `tls_scp_scu` examples for the `tokio` and\n`tls` features, and document them in the package README and CHANGELOG.\n\nCo-authored-by: Claude Fable 5.2 <noreply@anthropic.com>",
          "timestamp": "2026-12-31T09:32:24+08:00",
          "tree_id": "395c0da5bdaa161167e1f50dc5d827a423bf372f",
          "url": "https://github.com/xbmlz/dcm4rs/commit/73494bc33a11c0d1a1ed5ad428136f1a4d753fd2"
        },
        "date": 1798680873174,
        "tool": "cargo",
        "benches": [
          {
            "name": "sr/code",
            "value": 740,
            "range": "± 3",
            "unit": "ns/iter"
          },
          {
            "name": "sr/code_unknown",
            "value": 735,
            "range": "± 3",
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
            "value": 63,
            "range": "± 0",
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
            "value": 28,
            "range": "± 0",
            "unit": "ns/iter"
          },
          {
            "name": "sr/snomed_rt_to_ct",
            "value": 108,
            "range": "± 0",
            "unit": "ns/iter"
          },
          {
            "name": "fileset/records_10",
            "value": 47573,
            "range": "± 7873",
            "unit": "ns/iter"
          },
          {
            "name": "fileset/records_100",
            "value": 1206361,
            "range": "± 33701",
            "unit": "ns/iter"
          }
        ]
      }
    ]
  }
}