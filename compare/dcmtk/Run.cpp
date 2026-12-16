// Benchmark DCMTK on one input file.
//
// Usage: run <file> [iterations]
//
// Prints one JSON object with the parse, element-access and write timings in milliseconds,
// warmed up once and then measured `iterations` times. The layout matches the other runners so
// `compare/run.py` can put them side by side.

#include "dcmtk/config/osconfig.h"
#include "dcmtk/dcmdata/dctk.h"

#include <algorithm>
#include <chrono>
#include <cstdio>
#include <cstdlib>
#include <iostream>
#include <stdexcept>
#include <string>
#include <vector>

// Set by the build, because the installed DCMTK does not ship ofversion.h: Ubuntu's package
// generates it in the build tree and never installs it.
#ifndef RUNNER_PACKAGE_VERSION
#define RUNNER_PACKAGE_VERSION "unknown"
#endif

namespace {

template <typename Body>
std::vector<double> measure(int iterations, Body body) {
    body(); // warm up
    std::vector<double> runs;
    runs.reserve(static_cast<size_t>(iterations));
    for (int i = 0; i < iterations; i++) {
        const auto start = std::chrono::steady_clock::now();
        body();
        const auto end = std::chrono::steady_clock::now();
        runs.push_back(std::chrono::duration<double, std::milli>(end - start).count());
    }
    return runs;
}

std::string operation(std::vector<double> runs) {
    std::vector<double> ordered = runs;
    std::sort(ordered.begin(), ordered.end());
    const double median = ordered[ordered.size() / 2];
    const double p95 = ordered[std::min(ordered.size() * 95 / 100, ordered.size() - 1)];

    char cell[32];
    std::string values;
    for (size_t i = 0; i < runs.size(); i++) {
        std::snprintf(cell, sizeof(cell), "%.4f", runs[i]);
        if (i > 0) {
            values += ",";
        }
        values += cell;
    }
    std::snprintf(cell, sizeof(cell), "%.4f", median);
    std::string result = std::string("{\"median_ms\":") + cell;
    std::snprintf(cell, sizeof(cell), "%.4f", p95);
    result += ",\"p95_ms\":" + std::string(cell) + ",\"runs\":[" + values + "]}";
    return result;
}

// The case name is the file stem, without the directory, which is what the other runners report.
std::string file_stem(const std::string& path) {
    const size_t slash = path.find_last_of("/\\");
    const size_t start = slash == std::string::npos ? 0 : slash + 1;
    const size_t dot = path.find_last_of('.');
    if (dot == std::string::npos || dot < start) {
        return path.substr(start);
    }
    return path.substr(start, dot - start);
}

// Every implementation saves to a file next to the input, so the write timings include the I/O.
std::string output_path(const std::string& path) {
    const size_t slash = path.find_last_of("/\\");
    const size_t dot = path.find_last_of('.');
    if (dot == std::string::npos || (slash != std::string::npos && dot < slash)) {
        return path + ".out";
    }
    return path.substr(0, dot) + ".out";
}

// Count every item in every sequence, nested ones included.
size_t walk_items(DcmItem* item) {
    size_t total = 0;
    for (unsigned long i = 0; i < item->card(); ++i) {
        DcmElement* element = item->getElement(i);
        if (element == nullptr) {
            continue;
        }
        if (element->getVR() == EVR_SQ) {
            DcmSequenceOfItems* sequence = OFstatic_cast(DcmSequenceOfItems*, element);
            for (unsigned long j = 0; j < sequence->card(); ++j) {
                DcmItem* child = sequence->getItem(j);
                if (child != nullptr) {
                    total += 1 + walk_items(child);
                }
            }
        }
    }
    return total;
}

} // namespace

int main(int argc, char** argv) {
    if (argc < 2) {
        std::cerr << "usage: run <file> [iterations]\n";
        return 2;
    }
    const std::string path = argv[1];
    const int iterations = argc > 2 ? std::atoi(argv[2]) : 10;
    const std::string case_name = file_stem(path);
    const std::string output = output_path(path);

    try {
        // DCMTK's loadFile skips element values longer than maxReadLength (4096 bytes by default)
        // and reads them on first access instead. Every other implementation reads the whole
        // data set on parse, so ask for that here too.
        const Uint32 max_read_length = 0xFFFFFFFFu;
        const auto parse = measure(iterations, [&]() {
            DcmFileFormat parsed;
            const OFCondition status =
                parsed.loadFile(path.c_str(), EXS_Unknown, EGL_noChange, max_read_length);
            if (status.bad()) {
                throw std::runtime_error(std::string("load: ") + status.text());
            }
            if (parsed.getDataset() == nullptr) {
                throw std::runtime_error("no data set");
            }
        });

        DcmFileFormat file;
        const OFCondition loaded =
            file.loadFile(path.c_str(), EXS_Unknown, EGL_noChange, max_read_length);
        if (loaded.bad()) {
            throw std::runtime_error(std::string("load: ") + loaded.text());
        }
        DcmDataset* dataset = file.getDataset();
        if (dataset == nullptr) {
            throw std::runtime_error("no data set");
        }

        const auto access = measure(iterations, [&]() {
            // The same elements the other runners read.
            OFString name;
            OFString date;
            OFString series;
            Uint16 rows = 0;
            Uint16 columns = 0;
            if (dataset->findAndGetOFString(DCM_PatientName, name).bad() ||
                dataset->findAndGetOFString(DCM_StudyDate, date).bad() ||
                dataset->findAndGetUint16(DCM_Rows, rows).bad() ||
                dataset->findAndGetUint16(DCM_Columns, columns).bad() ||
                dataset->findAndGetOFString(DCM_SeriesInstanceUID, series).bad()) {
                throw std::runtime_error("missing element");
            }
        });

        const auto write = measure(iterations, [&]() {
            const OFCondition status = file.saveFile(output.c_str(), EXS_LittleEndianExplicit);
            if (status.bad()) {
                throw std::runtime_error(std::string("save: ") + status.text());
            }
        });

        // Walk every nested sequence item, so a lazy parser is timed for the work an eager one
        // did during parse.
        const auto walk = measure(iterations, [&]() {
            volatile size_t count = walk_items(dataset);
            (void)count;
        });

        std::cout << "{\"runner\":\"dcmtk\",\"version\":\"" << RUNNER_PACKAGE_VERSION
                  << "\",\"case\":\"" << case_name << "\",\"operations\":{"
                  << "\"parse\":" << operation(parse)
                  << ",\"access\":" << operation(access)
                  << ",\"walk\":" << operation(walk)
                  << ",\"write\":" << operation(write) << "}}" << std::endl;
    } catch (const std::exception& error) {
        std::cerr << "dcmtk: " << error.what() << std::endl;
        return 1;
    }
    return 0;
}
