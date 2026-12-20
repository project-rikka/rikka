using System;
using System.Diagnostics;
using Rikka;

const string Manifest = """
    id = "org.rikka.examples.focus_timer"
    name = { default = "Focus Timer", ja = "集中タイマー" }
    summary = { default = "Count down a focus session", ja = "集中する時間を計る" }
    icon = "timer"
    color = "#c2410c"
    categories = ["Utility"]

    [[settings]]
    key = "minutes"
    default = 25
    summary = { default = "Length of a session in minutes", ja = "1 回の長さ (分)" }
    minimum = 1
    maximum = 120

    [[actions]]
    id = "start"
    name = { default = "Start a session", ja = "集中を始める" }
    icon = "play_arrow"
    """;

const string English = """
    title = "Focus Timer"
    start = "Start"
    pause = "Pause"
    reset = "Reset"
    length = "{minutes, plural, one {# minute} other {# minutes}}"
    finished = "Finished at {when, time, short}"
    reason = "A focus session is running"
    """;

const string Japanese = """
    title = "集中タイマー"
    start = "開始"
    pause = "一時停止"
    reset = "リセット"
    length = "{minutes, plural, other {# 分}}"
    finished = "{when, time, short} に終了"
    reason = "集中タイマーが動いています"
    """;

var app = App.FromManifest(Manifest).AddCatalog("en.toml", English).AddCatalog("ja.toml", Japanese);
var timer = new FocusTimer(app.Settings);
app.Settings.OnChange(timer.SettingChanged);
var window = new WindowBuilder(timer.Declare)
    .Title(Sdk.Tr("title"))
    .Size(360, 280)
    .OnStart(timer.Shown);

try
{
    app.AddWindow(window).OnActivate(timer.Activate).Run();
}
catch (RikkaException exception)
{
    Console.Error.WriteLine($"focus_timer: {exception.Message}");
    return 1;
}
return 0;

/// <summary>A focus session: counting down while it runs, keeping the display awake.</summary>
internal sealed class FocusTimer(Settings settings)
{
    private const string Minutes = "minutes";
    private const string Tick = "tick";
    private const uint TickMilliseconds = 250;
    private const long Shortest = 1;
    private const long Longest = 120;

    private readonly Stopwatch clock = Stopwatch.StartNew();
    private TimeSpan deadline;
    private bool running;
    private TimeSpan? remaining;
    private long? finishedAt;
    private WakeLock? wake;
    private bool startWhenShown;

    private TimeSpan Length => TimeSpan.FromMinutes(settings.GetInt(Minutes));

    private TimeSpan Remaining => remaining ?? Length;

    private TimeSpan Left =>
        running ? TimeSpan.FromTicks(Math.Max(0, (deadline - clock.Elapsed).Ticks)) : Remaining;

    private void Start(Context context)
    {
        if (running)
        {
            return;
        }
        deadline = clock.Elapsed + Remaining;
        running = true;
        finishedAt = null;
        wake = new WakeLock(WakeKind.Display, Sdk.Tr("reason"));
        context.Every(Tick, TickMilliseconds, Ticked);
    }

    private void Pause(Context context)
    {
        remaining = Left;
        running = false;
        wake?.Dispose();
        wake = null;
        context.Cancel(Tick);
    }

    private void Toggle(Context context)
    {
        if (running)
        {
            Pause(context);
        }
        else
        {
            Start(context);
        }
    }

    private void Ticked(Context context)
    {
        if (Left > TimeSpan.Zero)
        {
            return;
        }
        Pause(context);
        remaining = null;
        finishedAt = DateTimeOffset.UtcNow.ToUnixTimeMilliseconds();
    }

    private void ChangeLength(long minutes)
    {
        try
        {
            settings.SetInt(Minutes, minutes);
        }
        catch (RikkaException)
        {
            return;
        }
        if (!running)
        {
            remaining = null;
        }
    }

    public void SettingChanged(string key)
    {
        if (key == Minutes && !running)
        {
            remaining = null;
        }
    }

    public void Declare(View view)
    {
        var minutes = settings.GetInt(Minutes);
        var adjustable = !running && !settings.IsLocked(Minutes);
        view.Column(() =>
            {
                view.Text(Sdk.FormatDuration((ulong)Left.TotalMilliseconds, DurationStyle.Digital))
                    .TextStyle(TextRole.Display);
                view.Row(() =>
                    {
                        view.Button(Sdk.Tr(running ? "pause" : "start")).OnPress(Toggle);
                        view.Button(Sdk.Tr("reset"))
                            .ButtonStyle(ButtonVariant.Secondary)
                            .Enabled(!running && Remaining != Length)
                            .OnPress(_ => remaining = null);
                    })
                    .Gap(Sdk.SpaceSnug);
                view.Row(() =>
                    {
                        view.Button("−")
                            .ButtonStyle(ButtonVariant.Secondary)
                            .Enabled(adjustable && minutes > Shortest)
                            .OnPress(_ => ChangeLength(minutes - 1));
                        using (var length = new MessageArgs().Int("minutes", minutes))
                        {
                            view.Text(Sdk.TrWith("length", length));
                        }
                        view.Button("+")
                            .ButtonStyle(ButtonVariant.Secondary)
                            .Enabled(adjustable && minutes < Longest)
                            .OnPress(_ => ChangeLength(minutes + 1));
                    })
                    .Gap(Sdk.SpaceSnug)
                    .AlignItems(Align.Center);
                if (finishedAt is long when)
                {
                    using var finished = new MessageArgs().Int("when", when);
                    view.Text(Sdk.TrWith("finished", finished)).TextStyle(TextRole.Caption);
                }
            })
            .Gap(Sdk.SpaceRoomy)
            .Padding(Sdk.SpaceLoose);
    }

    public void Shown(Context context)
    {
        if (startWhenShown)
        {
            startWhenShown = false;
            Start(context);
        }
    }

    /// <summary>Starts a session when the person picks the Start action, and brings the window forward.</summary>
    public void Activate(RunningApp app, Activation activation)
    {
        var wanted = activation.Action == "start";
        if (app.WindowCount == 0)
        {
            startWhenShown = wanted;
            return;
        }
        using var window = app.Window(0);
        window.Present();
        if (wanted && window.Post(Start) != Status.OK)
        {
            startWhenShown = true;
        }
    }
}
