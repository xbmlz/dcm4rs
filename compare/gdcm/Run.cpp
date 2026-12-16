// Benchmark GDCM on one input file.
//
// Usage: run <file> [iterations]
//
// Prints one JSON object with the parse, element-access and write timings in milliseconds,
// warmed up once and then measured `iterations` times. The layout matches the other runners so
// `compare/run.py` can put them side by side.

#include "gdcmAttribute.h"
#include "gdcmDataSet.h"
#include "gdcmFile.h"
#include "gdcmItem.h"
#include "gdcmReader.h"
#include "gdcmSequenceOfItems.h"
#include "gdcmStringFilter.h"
#include "gdcmWriter.h"

#include <algorithm>
#include <chrono>
#include <cstdio>
#include <cstdlib>
#include <iostream>
#include <stdexcept>
#include <string>
#include <vector>

// Set by the build, so the reported version is the package that was actually compiled against.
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
size_t walk_items(const gdcm::DataSet& dataset) {
    size_t total = 0;
    for (gdcm::DataSet::ConstIterator it = dataset.Begin(); it != dataset.End(); ++it) {
        const gdcm::DataElement& element = *it;
        if (element.GetVR() != gdcm::VR::SQ) {
            continue;
        }
        const gdcm::SequenceOfItems* sequence = element.GetValueAsSQ();
        if (sequence == nullptr) {
            continue;
        }
        for (unsigned int i = 1; i <= sequence->GetNumberOfItems(); ++i) {
            const gdcm::Item& item = sequence->GetItem(i);
            total += 1 + walk_items(item.GetNestedDataSet());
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
        const auto parse = measure(iterations, [&]() {
            gdcm::Reader parsed;
            parsed.SetFileName(path.c_str());
            if (!parsed.Read()) {
                throw std::runtime_error("read failed");
            }
            if (parsed.GetFile().GetDataSet().IsEmpty()) {
                throw std::runtime_error("no data set");
            }
        });

        gdcm::Reader reader;
        reader.SetFileName(path.c_str());
        if (!reader.Read()) {
            throw std::runtime_error("read failed");
        }
        gdcm::File& file = reader.GetFile();
        const gdcm::DataSet& dataset = file.GetDataSet();

        // StringFilter holds a copy of the file, so it is set up once and the lookups are what
        // the access timing measures.
        gdcm::StringFilter filter;
        filter.SetFile(file);

        const auto access = measure(iterations, [&]() {
            // The same elements the other runners read.
            const std::string name = filter.ToString(gdcm::Tag(0x0010, 0x0010));
            const std::string date = filter.ToString(gdcm::Tag(0x0008, 0x0020));
            const std::string series = filter.ToString(gdcm::Tag(0x0020, 0x000e));
            gdcm::Attribute<0x0028, 0x0010> rows;
            gdcm::Attribute<0x0028, 0x0011> columns;
            rows.SetFromDataSet(dataset);
            columns.SetFromDataSet(dataset);
            if (name.empty() || date.empty() || series.empty() || rows.GetValue() == 0 ||
                columns.GetValue() == 0) {
                throw std::runtime_error("missing element");
            }
        });

        const auto write = measure(iterations, [&]() {
            gdcm::Writer writer;
            writer.SetFileName(output.c_str());
            writer.SetFile(file);
            if (!writer.Write()) {
                throw std::runtime_error("write failed");
            }
        });

        // Walk every nested sequence item, so a lazy parser is timed for the work an eager one
        // did during parse.
        const auto walk = measure(iterations, [&]() {
            volatile size_t count = walk_items(dataset);
            (void)count;
        });

        std::cout << "{\"runner\":\"gdcm\",\"version\":\"" << RUNNER_PACKAGE_VERSION
                  << "\",\"case\":\"" << case_name << "\",\"operations\":{"
                  << "\"parse\":" << operation(parse)
                  << ",\"access\":" << operation(access)
                  << ",\"walk\":" << operation(walk)
                  << ",\"write\":" << operation(write) << "}}" << std::endl;
    } catch (const std::exception& error) {
        std::cerr << "gdcm: " << error.what() << std::endl;
        return 1;
    }
    return 0;
}
