using System.Runtime.CompilerServices;
using System.Runtime.InteropServices;

namespace Lre.Original.TrustedFixture;

[StructLayout(LayoutKind.Sequential, Pack = 4)]
struct Request
{
    internal uint Size, Abi, Sequence, Operation, Reserved0, Reserved1;
    internal static Request Make(uint sequence, uint operation)
        => new() { Size = 24, Abi = 1, Sequence = sequence, Operation = operation };
}
[StructLayout(LayoutKind.Sequential, Pack = 4)]
struct Reply
{
    internal uint Size, Abi, Sequence, Flags;
    internal int Credits, Quota, Days, Queued, CurrentLevel, Result, Value, ClockDays;
    internal uint GlobalF32, DeadlineF32, Operation, Stage;
}
public static unsafe class Entry
{
    [UnmanagedCallersOnly(CallConvs = new[] { typeof(CallConvCdecl) })]
    public static int Run(nint context, nint callbackAddress)
    {
        if (context == 0 || callbackAddress == 0 || sizeof(Request) != 24 || sizeof(Reply) != 64) return 90;
        try
        {
            var rpc = (delegate* unmanaged[Cdecl]<nint, Request*, Reply*, int>)callbackAddress;
            Reply initial = default;
            var req = Request.Make(1, 1);
            var wrong = req;
            wrong.Abi = 42;
            if (rpc(context, &wrong, &initial) != -1 || initial.Size != 0) return 101;
            wrong = req;
            wrong.Operation = 444;
            if (rpc(context, &wrong, &initial) != -2 || initial.Size != 0) return 102;
            wrong = req;
            wrong.Sequence = 3;
            if (rpc(context, &wrong, &initial) != -3 || initial.Size != 0) return 103;
            wrong = Request.Make(1, 3);
            if (rpc(context, &wrong, &initial) != -4 || initial.Size != 0) return 104;
            if (rpc(context, null, &initial) != -6 || rpc(context, &req, null) != -6) return 105;
            if (!Read(rpc,context,1,1,1,0,out var start) || start.Credits != 60 || start.Quota != 130 || start.Days != 3 ||
                start.Queued != 0 || start.CurrentLevel != 0 || start.Flags != 0) return 106;
            if (!Read(rpc,context,2,2,2,1,out var quote) || quote.Value != 30 || quote.Credits != 60 || quote.Queued != 0) return 107;
            if (!Read(rpc,context,3,3,3,2,out var items) || items.Value != 2 || items.Credits != 30 || items.Queued != 2) return 108;

            wrong = Request.Make(3, 3);
            if (rpc(context, &wrong, &initial) != -3 || initial.Size != 0) return 109;
            if (!Read(rpc,context,4,4,4,3,out var offer) || offer.Value != 0 || offer.Credits != 30 || offer.Flags != 0) return 110;
            if (!Read(rpc,context,5,5,5,4,out var travel) || travel.Value != 5 || travel.Credits != 30 ||
                travel.CurrentLevel != 0 || travel.Flags != 1) return 111;
            if (!Read(rpc,context,6,6,6,4,out var clock) || clock.Value != 30 || clock.Flags != 3 ||
                clock.ClockDays != 2 || clock.Days != 3 ||
                clock.GlobalF32 != BitConverter.SingleToUInt32Bits(141.99997f) ||
                clock.DeadlineF32 != BitConverter.SingleToUInt32Bits(3198.003f)) return 112;
            if (!Read(rpc,context,7,1,1,4,out var last) || last.Credits != 30 || last.Queued != 2 ||
                last.Days != 3 || last.Flags != 1 || last.CurrentLevel != 0 || last.Quota != 130 ||
                last.GlobalF32 != 0 || last.DeadlineF32 != 0) return 113;
            return 0;
        }
        catch
        {
            // No managed exception is allowed to cross the native caller boundary.
            return 199;
        }
    }

    [StructLayout(LayoutKind.Sequential)]
    public struct NativePlayer
    {
        internal ulong Tick;
        internal float X, Y, Z, YawRadians, Stamina, CarryWeight;
        internal uint Grounded, Available, Reserved0, Reserved1;
    }

    [StructLayout(LayoutKind.Sequential)]
    public struct NativeApi
    {
        internal uint Size, Abi;
        internal delegate* unmanaged[Cdecl]<nint, uint, NativePlayer*, uint, int> ReadPlayer;
    }

    [UnmanagedCallersOnly(CallConvs = new[] { typeof(CallConvCdecl) })]
    public static int RunLiveSnapshot(nint context, NativeApi* api, NativePlayer* output)
    {
        if (context == 0 || api == null || output == null ||
            sizeof(NativePlayer) != 48 || sizeof(NativeApi) != 16 ||
            api->Size != 16 || api->Abi != 2 || api->ReadPlayer == null) return 201;
        try
        {
            NativePlayer a = default, b = default;
            if (api->ReadPlayer(context, 0, &a, 48) != 0 ||
                api->ReadPlayer(context, 0, &b, 48) != 0 ||
                !new ReadOnlySpan<byte>(&a,48).SequenceEqual(new ReadOnlySpan<byte>(&b,48)))
                return 202;
            if (a.Available != 31 || a.Reserved0 != 0 || a.Reserved1 != 0 ||
                !float.IsFinite(a.X) || !float.IsFinite(a.Y) || !float.IsFinite(a.Z) ||
                !float.IsFinite(a.YawRadians) || a.Stamina < 0 || a.Stamina > 1 ||
                a.CarryWeight < 1 || a.CarryWeight > 10 || a.Grounded > 1)
                return 203;
            if (api->ReadPlayer(context, 1, &b, 48) != -2 ||
                api->ReadPlayer(context, 0, &b, 47) != -1 ||
                api->ReadPlayer(context, 0, null, 48) != -6)
                return 204;
            *output = a;
            return 0;
        }
        catch { return 299; }
    }
    [StructLayout(LayoutKind.Sequential)]
    public struct SetStaminaRequest
    {
        internal uint Size, Abi;
        internal ulong SnapshotTick, Sequence;
        internal uint PlayerIndex;
        internal float Meter;
    }
    [StructLayout(LayoutKind.Sequential)]
    public struct CommandApi
    {
        internal uint Size, Abi;
        internal delegate* unmanaged[Cdecl]<nint, SetStaminaRequest*, int> Set;
    }
    [UnmanagedCallersOnly(CallConvs = new[] { typeof(CallConvCdecl) })]
    public static int RunStaminaCommand(nint context, CommandApi* api, ulong snapshotTick)
    {
        if(context==0 || api==null || sizeof(SetStaminaRequest)!=32 ||
           api->Abi!=3 || api->Size!=16 || api->Set==null) return 301;
        try {
            SetStaminaRequest request=new(){Size=32,Abi=3,SnapshotTick=snapshotTick,
                Sequence=1,PlayerIndex=0,Meter=float.NaN};
            if(api->Set(context,&request)!=-2)return 302;
            request.Meter=.55f;request.PlayerIndex=1;
            if(api->Set(context,&request)!=-2)return 303;
            request.PlayerIndex=0;request.SnapshotTick=snapshotTick-1;
            if(api->Set(context,&request)!=-3)return 304;
            request.SnapshotTick=snapshotTick;
            if(api->Set(context,&request)!=0||api->Set(context,&request)!=-3)return 305;
            return 0;
        } catch {return 399;}
    }
    private static bool Read(delegate* unmanaged[Cdecl]<nint,Request*,Reply*,int> rpc,
        nint context,uint seq,uint op,int result,uint stage,out Reply reply)
    {
        var req = Request.Make(seq,op);
        Reply current = default;
        int ok = rpc(context,&req,&current);
        reply = current;
        return ok == 0 && current.Size == 64 && current.Abi == 1 && current.Sequence == seq &&
               current.Operation == op && current.Result == result && current.Stage == stage;
    }
}
