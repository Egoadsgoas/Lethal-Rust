using System.Globalization;
using System.Runtime.CompilerServices;
using System.Runtime.InteropServices;
using System.Text;

namespace Lre.Original.Terminal;

// First-party terminal ABI. Every pointer is borrowed for one synchronous call.
public static unsafe class Entry
{
    private const uint Abi = 4;
    private const uint Fixture = 1;
    private static readonly UTF8Encoding Utf8 = new(false, true);

    [StructLayout(LayoutKind.Sequential)]
    public struct Registry
    {
        internal uint Size, Abi, Flags, Reserved;
        internal delegate* unmanaged[Cdecl]<nint, Record*, int> AddItem, AddRoute;
    }

    [StructLayout(LayoutKind.Sequential)]
    public struct Record
    {
        internal uint Size, Abi;
        internal int Price;
        internal uint IdLength, NameLength, DescriptionLength, CommandLength, Reserved;
        internal byte* Id, Name, Description, Command;
    }

    [StructLayout(LayoutKind.Sequential)]
    public struct Dispatch
    {
        internal uint Size, Abi, Flags, InputLength, OutputCapacity, OutputLength;
        internal byte* Input, Output;
    }

    private sealed record Listing(bool Route, string Id, string Name, int Price,
                                  string Description, string Command);

    // Accessed only when Rust explicitly supplies the QA flag for this host.
    private static class TestCatalog
    {
        internal static readonly Listing[] Entries = {
            new(false, "qa_probe", "QA Probe", 7, "Test instrument · проверка UTF-8", "probe"),
            new(false, "qa_relay", "QA Relay", 11, "Test relay for batch preview", "relay"),
            new(true, "qa_route", "QA Route", 0, "Test destination · no travel binding", "testgate")
        };
    }

    private static Listing[] Catalog(uint flags) =>
        flags == Fixture ? TestCatalog.Entries : Array.Empty<Listing>();

    [UnmanagedCallersOnly(CallConvs = new[] { typeof(CallConvCdecl) })]
    public static int RegisterTerminal(nint context, Registry* api)
    {
        if (context == 0 || api == null || sizeof(Registry) != 32 || sizeof(Record) != 64 ||
            api->Size != 32 || api->Abi != Abi || api->Flags > Fixture || api->Reserved != 0 ||
            api->AddItem == null || api->AddRoute == null) return -1;
        try
        {
            foreach (var e in Catalog(api->Flags))
            {
                var id = Utf8.GetBytes(e.Id);
                var name = Utf8.GetBytes(e.Name);
                var desc = Utf8.GetBytes(e.Description);
                var command = Utf8.GetBytes(e.Command);
                fixed (byte* i = id, n = name, d = desc, c = command)
                {
                    var record = new Record {
                        Size = 64, Abi = Abi, Price = e.Price,
                        Id = i, IdLength = (uint)id.Length, Name = n, NameLength = (uint)name.Length,
                        Description = d, DescriptionLength = (uint)desc.Length,
                        Command = c, CommandLength = (uint)command.Length
                    };
                    var add = e.Route ? api->AddRoute : api->AddItem;
                    int status = add(context, &record);
                    if (status != 0) return status;
                }
            }
            return 0;
        }
        catch { return -5; }
    }

    // Pure quote only. This ABI has no access to balances, inventory or travel.
    private static string Preview(string args, Listing[] catalog)
    {
        const string refused = "PREVIEW REFUSED - invalid or unsupported basket.";
        var lines = args.Split(' ', StringSplitOptions.RemoveEmptyEntries);
        if (lines.Length is < 1 or > 32) return refused;
        var seen = new HashSet<string>(StringComparer.Ordinal);
        int count = 0, total = 0;
        foreach (var line in lines)
        {
            int colon = line.IndexOf(':');
            if (colon < 1 || !int.TryParse(line.AsSpan(colon + 1), NumberStyles.None,
                                         CultureInfo.InvariantCulture, out int qty) ||
                qty is < 1 or > 99 || count + qty > 99) return refused;
            string id = line[..colon];
            var item = Array.Find(catalog, e => !e.Route && e.Id == id);
            if (item == null || !seen.Add(id)) return refused;
            count += qty;
            total = checked(total + item.Price * qty);
        }
        return FormattableString.Invariant($"PREVIEW ONLY - {count} units, {total} credits. No debit or delivery.");
    }

    private static string? Handle(string text, uint flags)
    {
        var catalog = Catalog(flags);
        if (text.Equals("bridge status", StringComparison.OrdinalIgnoreCase))
            return FormattableString.Invariant($"CoreCLR {Environment.Version} / terminal ABI {Abi} / {catalog.Length} entries");
        if (text.StartsWith("bridge echo ", StringComparison.OrdinalIgnoreCase))
            return text["bridge echo ".Length..];
        if (text.Equals("bridge preview", StringComparison.OrdinalIgnoreCase))
            return Preview("", catalog);
        if (text.StartsWith("bridge preview ", StringComparison.OrdinalIgnoreCase))
            return Preview(text["bridge preview ".Length..], catalog);
        return null;
    }

    [UnmanagedCallersOnly(CallConvs = new[] { typeof(CallConvCdecl) })]
    public static int DispatchTerminal(Dispatch* request)
    {
        if (request == null || sizeof(Dispatch) != 40 || request->Size != 40 ||
            request->Abi != Abi || request->Flags > Fixture || request->OutputLength != 0 ||
            request->Input == null || request->InputLength is 0 or > 1024 ||
            request->Output == null || request->OutputCapacity is 0 or > 4096) return -1;
        try
        {
            string text = Utf8.GetString(request->Input, (int)request->InputLength);
            if (text.Any(char.IsControl)) return -2;
            string? reply = Handle(text.Trim(), request->Flags);
            if (reply == null) return 0;
            if (Utf8.GetByteCount(reply) > request->OutputCapacity) return -2;
            var output = new Span<byte>(request->Output, (int)request->OutputCapacity);
            request->OutputLength = (uint)Utf8.GetBytes(reply.AsSpan(), output);
            return 1;
        }
        catch (DecoderFallbackException) { return -2; }
        catch { return -5; }
    }
}
