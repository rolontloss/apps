Ask a question out loud and read a short answer a few seconds later. Hold **Ask** while you speak and let go, or tap
it, speak and tap the check. The answer is two to four short sentences, written for the round screen; turn the crown
or swipe for the rest. **Follow up** asks again with the last question and answer in mind, a few times in a row.

The last ten questions and answers stay on the watch, newest first under **Ask**: tap one to read it again or follow
up on it. Long-press **Ask** in Apps and choose **Add widget** for a card with the last answer's first line.

The phone does the work. FMC Companion turns your speech into text with Groq's Whisper and sends the question to
Claude (Anthropic's `claude-haiku-5-5`) with your own API keys. Both keys stay on the phone and never go to the watch.
You pay Anthropic and Groq for what you use; a question costs a small fraction of a cent.

Your voice and the question travel over the watch's Bluetooth link to the phone, where anyone close enough could
listen in, then to Groq and Anthropic. The watch keeps no recording.

## Setup

1. Get an API key at console.anthropic.com (API keys, Create key) and a Groq key at console.groq.com (API Keys).
2. In FMC Companion, open Apps, Ask, Settings, paste the Anthropic key and tap **Save**.
3. On the same page in FMC Companion, open **Groq API key** under Groq Transcription and paste the Groq key.
4. Ask your first question. When FMC Companion asks, allow Groq Transcription and `api.anthropic.com` for Ask.

## Requirements

- The [patched firmware](/firmware) and an [App Loader](/firmware) with the mic: loader 6 or later on the Watch Pro 2,
  loader 15 or later on the Watch 3 Pro.
- **FMC Companion** with voice transcription (`audio.transcribe`, fmctools/companion#73) on the phone the watch is
  paired with, iOS or Android.
- An Anthropic API key and a Groq API key.
