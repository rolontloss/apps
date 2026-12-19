# Fall alert: how it works and how to set up the phone side

A helper, not a medical device and not an emergency service. It calls nobody: it asks a service you set up to
alert people, and a person has to call 911. Read "Limits" before relying on it.

## On the watch

The detector in `src/detect.rs` looks at every accelerometer sample (25 a second): a free fall (under 0.6 g for at
least 120 ms), an impact of 2.5 g or more within 1 s, then 2 s of lying still (within 0.3 g of 1 g, no axis drifting
more than 0.4 g) after a 1 s settle, in a position at least 40 degrees away from the last calm one before the fall.
`src/detect.rs`'s tests run fake sensor streams: falls forward, sideways, from a ladder, lying and breathing; and
sitting down hard, a sofa, clapping, a jump, jumping jacks, running, a stumble caught on a railing, lying down in
bed, a watch dropped on or put down on a table. Thresholds come from those streams, not from recordings of real
falls.

It runs in two places:

- **While the app is open**, in the app (`Api::accelerometer`).
- **While it is closed**, with **In background** turned on at the top of the app's screen (off until you turn it on).
  The firmware then runs the same detector (a copy in the SDK's `wp2-core/src/fall.rs`, a small "resident" the App
  Loader installs) on the batches the watch reads for its step count anyway. After a fall it lights the screen and
  opens this app, from the watch face or from inside another app. It needs the patched firmware with stub 20 and
  the App Loader that comes with it; on an older one the switch is not shown. Turning it off, or deleting the app,
  unloads it.

After a fall: the motor buzzes hard every second, the screen stays on and asks **Are you OK?** with a 30 s
countdown. A tap anywhere, or the crown, answers it. With no answer, the phone gets the alert (below). After that,
**I'm OK** sends the all-clear.

## On the phone

FMC Companion does the request; this app adds no phone code.

| Step | Request (`crates/companion-rpc`) |
|---|---|
| App start | `storage.get alert.url`, then `caps` (is `http.request` allowed?) |
| Nobody answered | `http.request POST <alert.url>` with a `fall` message, again every 3-20 s until a 2xx, then `notify` ("Fall alert") on the phone itself |
| I'm OK after that | `POST` an `ok` message |
| Test | `POST` a `test` message after a 10 s countdown |

A token the service needs is a header set on the app's page in FMC Companion (`http:<host>`, Headers): it stays on
the phone.

**Setting `alert.url`.** The watch types nothing. FMC Companion has no screen to edit an app's storage yet: the
`fmc://set?app=fall-alert&key=alert.url&value=https://...` link from the companion branch `app-setting-link`
(a prototype, not merged) does it. Until something like it ships, the address can't be set on a stock FMC Companion.

### The message

The body is JSON, described by [`message.schema.json`](message.schema.json) (version 1):

```json
{"event": "fall", "v": 1, "time": 1797000000, "lat": 47.6062095, "lon": -122.3320708}
```

| Field | |
|---|---|
| `event` | `fall`, `ok` (answered after the alert went out) or `test` |
| `v` | message version, 1. The app's first build sent `{"event": ...}` alone; read a missing `v` as 0 |
| `time` | Unix seconds (UTC) of the fall, the tap or the test. Left out while the watch clock has never been set from the phone |
| `lat`, `lon` | degrees, from the watch's GPS. Only in a `fall` and only when the GPS has a fix: the app turns it on at the fall, and a fix that comes later goes with the next try |

How versions work: a new field keeps `v`, and readers ignore fields they don't know. A change that would break a
reader (a field renamed, removed or with a new meaning) raises `v`, and the blueprint learns the new version in the
same change. Two checks hold this together: the app's tests (`src/message.rs`) check every message it can build
against the schema, and `scripts/check-blueprints` (part of `make check` and of CI) fails if the blueprint reads a
field the schema lacks, misses an `event`, or doesn't know the newest `v`.

What crosses Bluetooth: the address, the event and its time, and after a fall the position. The position goes to the
address you set and nowhere else.

### Home Assistant: the blueprint

[`blueprint.yaml`](blueprint.yaml) is an automation blueprint. Import it in Home Assistant (Settings, Automations &
scenes, Blueprints, Import blueprint) from:

```text
https://github.com/fmctools/apps/blob/main/apps/fall-alert/blueprint.yaml
```

Then make an automation from it and pick:

- **Webhook ID**: long and random. It is the only secret, and it crosses Bluetooth inside the request: change it if
  the watch is lost. `alert.url` is then `https://<your Home Assistant>/api/webhook/<the ID>`.
- **Only from the home network**: on by default, as for every new Home Assistant webhook. Home Assistant then
  ignores a request from outside the home network, and still answers it with 200, so the watch shows "Alert sent"
  while nobody was told. For falls away from home, turn it off and make Home Assistant reachable from the internet
  (Home Assistant Cloud, or your own domain with HTTPS). FMC Companion sends from the phone's own connection, which
  is outside your network whenever the phone is on cellular.
- **Phones**: every phone with the Home Assistant app that should get the alert. On each iPhone, allow Critical
  Alerts for the Home Assistant app once: the alert then sounds on silent and in Do Not Disturb. On Android it goes
  to the alarm stream.
- Optional, under "The house": lights (on at full brightness, or flash first), a spoken message on speakers (a TTS
  engine and media players), sirens (off again with the all-clear or after the minutes you set), and doors to
  unlock so help can get in (they stay unlocked until someone locks them).

What it does: `fall` sends the critical notification (with a map link when the message has a position) and runs the
house actions. `ok` sends the all-clear, stops the siren and cancels what the fall's run still had pending. `test`
sends "Fall alert test received (blueprint 1.0.0, message v1)" to the same phones. A message from a newer app (a
higher `v`) still alerts, with a note to update the blueprint.

Home Assistant answers 200 whether or not the automation ran, so the watch's "Alert sent" only means Home
Assistant got the request. Run **Test** from away from home and check that the phones show the test notification.

Other services work the same way if they take a POST: an SMS or voice-call API (Twilio and the like, token as a
header), ntfy, Pushover. iOS itself can't send an SMS or place a call without a person tapping, so the phone can only
ask a service to do it.

## Limits

- **It calls no one.** The people the service alerts have to come or call 911. If the phone, the network or the
  service fails, nobody hears about the fall.
- **The phone.** It must be in Bluetooth range with FMC Companion running and a network. On iPhone, FMC Companion
  runs in the background only when Bluetooth wakes it (about 10 s per wake); whether the watch's message wakes it
  is not yet verified on a real iPhone. The watch keeps resending the fall until the service answers 2xx.
- **In background** needs the patched firmware with stub 20 and its App Loader, and was tested in the emulators
  only. Whether the watch reads the accelerometer in its deep sleep (screen off for a long time) is not tested on a
  real watch: if it doesn't, the background watch sees nothing then. Its cost, measured in the Watch Pro 2
  emulator: about 5,400 instructions per batch of 5 samples at about 5 batches a second (some 26,000 instructions a
  second), and about 4.8 KiB of RAM. The battery cost on a real watch is not measured.
- **While the app is open**, leaving it, a call or a notification over it (`PAUSE`) stops the app's own watching;
  with In background on, the firmware keeps watching.
- **25 samples a second.** That is what the stock runs the accelerometer at. A real impact lasts tens of
  milliseconds, so the sensor's own filter and the low rate show it smaller than it was; whether 2.5 g is reached
  on a real watch in a real fall is not measured. Recordings from a real watch (`motion()` batches, thrown onto a
  mattress, a dummy fall) should set `IMPACT_MG` before anyone relies on this. The emulator only takes up to 2 g per
  axis (its `a` input ignores larger values), so it tests the app's path, not the threshold.
- **Detection.** Tuned on synthetic streams, not real falls. Misses: falls without a free fall (sliding down,
  collapsing slowly), soft landings, getting up within about 3 s. False questions: a watch dropped from a height that
  lands in another position.
- **The position** comes from the watch's GPS, which needs open sky and can take minutes to get a fix after it
  starts at the fall. Indoors there is often none: the message then has no `lat`/`lon`.
- **Battery**: the accelerometer runs anyway (the watch counts steps with it). Holding the screen on during the
  question costs display power for 30 s, and the GPS runs from the fall until the question is answered.
