// Benchmark dcm4che on one input file.
//
// Usage: java -cp lib/*:. Run <file> [iterations]
//
// Prints one JSON object with the parse, element-access and write timings in milliseconds,
// warmed up once and then measured `iterations` times. The layout matches the other runners so
// `compare/run.py` can put them side by side.

import java.io.File;
import java.io.FileOutputStream;
import java.util.ArrayList;
import java.util.Arrays;
import java.util.List;
import java.util.Locale;

import org.dcm4che3.data.Attributes;
import org.dcm4che3.data.Sequence;
import org.dcm4che3.data.Tag;
import org.dcm4che3.data.UID;
import org.dcm4che3.data.VR;
import org.dcm4che3.io.DicomInputStream;
import org.dcm4che3.io.DicomOutputStream;

public class Run {
    public static void main(String[] args) throws Exception {
        if (args.length < 1) {
            System.err.println("usage: java -cp lib/*:. Run <file> [iterations]");
            System.exit(2);
        }
        File file = new File(args[0]);
        int iterations = args.length > 1 ? Integer.parseInt(args[1]) : 10;
        String caseName = file.getName().replaceAll("\\.(dcm|DCM)$", "");

        List<Double> parse = measure(iterations, () -> {
            try (DicomInputStream in = new DicomInputStream(file)) {
                Attributes attributes = in.readDataset();
                if (attributes == null) {
                    throw new IllegalStateException("no data set");
                }
            }
        });

        Attributes dataset;
        try (DicomInputStream in = new DicomInputStream(file)) {
            dataset = in.readDataset();
        }

        List<Double> access = measure(iterations, () -> {
            // The same elements the other runners read.
            String name = dataset.getString(Tag.PatientName);
            String date = dataset.getString(Tag.StudyDate);
            int rows = dataset.getInt(Tag.Rows, -1);
            int columns = dataset.getInt(Tag.Columns, -1);
            String series = dataset.getString(Tag.SeriesInstanceUID);
            if (name == null || date == null || rows < 0 || columns < 0 || series == null) {
                throw new IllegalStateException("missing element");
            }
        });

        // Every implementation saves to a file, so the comparison includes the same I/O.
        File output = new File(args[0].replaceAll("\\.(dcm|DCM)$", "") + ".out");
        List<Double> write = measure(iterations, () -> {
            try {
                Attributes fmi = dataset.createFileMetaInformation(UID.ExplicitVRLittleEndian);
                try (FileOutputStream out = new FileOutputStream(output);
                        DicomOutputStream dos = new DicomOutputStream(out, UID.ExplicitVRLittleEndian)) {
                    // The first argument is the file meta, the second the data set.
                    dos.writeDataset(fmi, dataset);
                }
            } catch (Exception error) {
                throw new IllegalStateException(error);
            }
        });

        // Walk every nested sequence item, so a lazy parser is timed for the work an eager one
        // did during parse.
        List<Double> walk = measure(iterations, () -> {
            walkItems(dataset);
        });

        String version = Attributes.class.getPackage().getImplementationVersion();
        System.out.println(
                "{\"runner\":\"dcm4che\",\"version\":\"" + (version == null ? "unknown" : version)
                        + "\",\"case\":\"" + caseName + "\",\"operations\":{"
                        + "\"parse\":" + operation(parse)
                        + ",\"access\":" + operation(access)
                        + ",\"walk\":" + operation(walk)
                        + ",\"write\":" + operation(write)
                        + "}}");
    }

    /// Count every item in every sequence, nested ones included.
    static int walkItems(Attributes dataset) {
        int total = 0;
        for (int tag : dataset.tags()) {
            if (dataset.getVR(tag) == VR.SQ) {
                Sequence sequence = dataset.getSequence(tag);
                if (sequence != null) {
                    for (Attributes item : sequence) {
                        total += 1 + walkItems(item);
                    }
                }
            }
        }
        return total;
    }

    interface Body {
        void run() throws Exception;
    }

    static List<Double> measure(int iterations, Body body) throws Exception {
        body.run(); // warm up
        List<Double> runs = new ArrayList<>();
        for (int i = 0; i < iterations; i++) {
            long start = System.nanoTime();
            body.run();
            runs.add((System.nanoTime() - start) / 1_000_000.0);
        }
        return runs;
    }

    static String operation(List<Double> runs) {
        List<Double> ordered = new ArrayList<>(runs);
        ordered.sort(Double::compare);
        double median = ordered.get(ordered.size() / 2);
        double p95 = ordered.get(Math.min((int) (ordered.size() * 0.95), ordered.size() - 1));
        String values = String.join(",", runs.stream()
                .map(value -> String.format(Locale.ROOT, "%.4f", value))
                .toList());
        return String.format(Locale.ROOT, "{\"median_ms\":%.4f,\"p95_ms\":%.4f,\"runs\":[%s]}",
                median, p95, values);
    }
}
