Ask a question out loud and read a short answer a few seconds later. Hold **Ask** while you speak and let go, or tap
it, speak and tap the check. The answer is two to four short sentences, written for the round screen; turn the crown
or swipe for the rest. **Follow up** asks again with the last question and answer in mind, a few times in a row.

The last ten questions and answers stay on the watch, newest first under **Ask**: tap one to read it again or follow
up on it. Long-press **Ask** in Apps and choose **Add widget** for a card with the last answer's first line.

The phone does the work. FMC Companion turns your speech into text on the phone itself, with Apple's on-device
speech recognition, and sends the question to Claude (Anthropic's `claude-haiku-5-5`) with your own API key. Your
voice isn't uploaded or saved anywhere, and the key stays on the phone and never goes to the watch. You pay Anthropic
for what you use; a question costs a small fraction of a cent.

Your voice travels over the watch's Bluetooth link to the phone, where anyone close enough could listen in. Only the
question's text leaves the phone, to Anthropic. The watch keeps no recording.

## Setup

1. Get an API key at console.anthropic.com (API keys, Create key).
2. In FMC Companion, open Apps, Ask, Settings, paste the key and tap **Save**.
3. Ask your first question. When FMC Companion asks, allow Speech Recognition and `api.anthropic.com` for Ask.

## Requirements

- The [patched firmware](/firmware) and an [App Loader](/firmware) with the mic: loader 6 or later on the Watch Pro 2,
  loader 15 or later on the Watch 3 Pro.
- **FMC Companion** for iPhone with on-device speech recognition (`audio.transcribe`), on the phone the watch is
  paired with. Android doesn't recognize speech for watch apps yet.
- An Anthropic API key.
