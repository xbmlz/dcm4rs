// Benchmark fo-dicom on one input file.
//
// Usage: dotnet run --project compare/fodicom -- <file> [iterations]
//
// Prints one JSON object with the parse, element-access and write timings in milliseconds,
// warmed up once and then measured `iterations` times. The layout matches the other runners so
// `compare/run.py` can put them side by side.

using System;
using System.Collections.Generic;
using System.Diagnostics;
using System.Globalization;
using System.IO;
using System.Linq;
using System.Text;
using Dicom;

public static class Program
{
    public static int Main(string[] args)
    {
        if (args.Length < 1)
        {
            Console.Error.WriteLine("usage: compare-fodicom <file> [iterations]");
            return 2;
        }
        var path = args[0];
        var iterations = args.Length > 1 ? int.Parse(args[1], CultureInfo.InvariantCulture) : 10;
        var caseName = Path.GetFileNameWithoutExtension(path);

        var parse = Measure(iterations, () => DicomFile.Open(path));

        var dataset = DicomFile.Open(path).Dataset;

        var access = Measure(iterations, () =>
        {
            // The same elements the other runners read.
            _ = dataset.GetSingleValue<string>(DicomTag.PatientName);
            _ = dataset.GetSingleValue<string>(DicomTag.StudyDate);
            _ = dataset.GetSingleValue<ushort>(DicomTag.Rows);
            _ = dataset.GetSingleValue<ushort>(DicomTag.Columns);
            _ = dataset.GetSingleValue<string>(DicomTag.SeriesInstanceUID);
        });

        var write = Measure(iterations, () =>
        {
            using var stream = new MemoryStream();
            DicomFile.Open(path).Save(stream);
        });

        var version = typeof(DicomFile).Assembly.GetName().Version?.ToString() ?? "unknown";
        Console.Out.WriteLine(
            $"{{\"runner\":\"fo-dicom\",\"version\":\"{version}\",\"case\":\"{caseName}\",\"operations\":{{" +
            $"\"parse\":{Operation(parse)},\"access\":{Operation(access)},\"write\":{Operation(write)}}}}}");
        return 0;
    }

    private static List<double> Measure(int iterations, Action body)
    {
        body();
        var runs = new List<double>();
        for (var i = 0; i < iterations; i++)
        {
            var start = Stopwatch.StartNew();
            body();
            runs.Add(start.Elapsed.TotalMilliseconds);
        }
        return runs;
    }

    private static string Operation(List<double> runs)
    {
        var ordered = runs.OrderBy(value => value).ToList();
        var median = ordered[ordered.Count / 2];
        var p95 = ordered[Math.Min((int)(ordered.Count * 0.95), ordered.Count - 1)];
        var values = string.Join(",", runs.Select(v => v.ToString("F4", CultureInfo.InvariantCulture)));
        return string.Format(
            CultureInfo.InvariantCulture,
            "{{\"median_ms\":{0:F4},\"p95_ms\":{1:F4},\"runs\":[{2}]}}",
            median, p95, values);
    }
}
