Fall alert watches the watch's motion sensor for a hard fall: a moment of falling, a hard impact, then lying still
in a new position. When it sees one, the watch buzzes and asks **Are you OK?** for 30 seconds. Tap the screen or
press the crown to say you are fine. If nobody answers, FMC Companion on your phone sends a request to a web
address you chose, such as a Home Assistant webhook, and the service behind that address alerts the people you set
up there.

**This is a helper, not a medical device or an emergency service.** It never calls 911 or anyone else. It asks a
service you set up to alert people, and one of them has to come or call for help. It can miss falls, and it can ask
when you did not fall. The alert needs your phone nearby, linked to the watch, with FMC Companion running and a
network connection. iPhone may not wake FMC Companion in time while it is in the background. Do not rely on it as
your only way to get help.

**In background** (at the top of the app's screen, off until you turn it on) keeps watching while the app is
closed: after a fall the watch lights up and opens Fall alert, from the watch face or from another app. It needs
the patched firmware with stub 20 and its App Loader; without them the switch is not shown and the app watches only
while it is open. It has been tested in the emulator only, not yet on a watch.

What counts as a hard fall: your wrist drops freely, hits something hard, and then stays still for a few seconds. A
slow slide to the floor, a soft landing, or getting right back up is not detected. A watch that is not on your
wrist and drops off a table can look like a fall; tap to cancel.

**Test** runs the same steps with a 10 second countdown and sends a test request, so you can check the whole path
before you need it.

## Setup

1. Make a web address that alerts your people when it gets a POST request. For Home Assistant, import the app's
   blueprint (`apps/fall-alert/blueprint.yaml` in the apps repository): it sends a critical alert with a map link
   to the phones you pick and can turn on lights, speak on speakers, sound a siren and unlock a door. New Home
   Assistant webhooks only accept requests from your home network. For alerts from anywhere, turn that off in the
   blueprint and make Home Assistant reachable from the internet. The address must be `https://`.
2. Save the address on your phone for this app under the key `alert.url`.
3. If the service needs a token, add it in FMC Companion on this app's page, under the address, as a header. It stays
   on your phone.
4. Open the app and tap **Test**, from away from home if you want alerts there too. Allow the request in FMC
   Companion when your phone asks, and check that the test reached your people.

What is sent: `{"event":"fall","v":1,...}` (or `ok` when you tap after the alert went out, or `test`), the time of
the fall, and with a fall your position when the watch's GPS has a fix. It goes only to the address you set.
Details: the app's README and `message.schema.json`.

## Requirements

The [patched firmware](/firmware) and an [App Loader](/firmware) with motion sensors, and
[FMC Companion](https://github.com/fmctools/companion) on your phone. In background needs firmware stub 20 and its
App Loader.
