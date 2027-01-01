# Discord voice in Glint

> **Limited availability** · Discord restricts desktop voice access. Some accounts cannot authorize Glint. Media, sound, timers and other features work without a Discord account.

## Connect your account

1. Start the official Discord desktop app on Windows. Sign in to the account that will join the voice channel.
2. Right-click Glint, then choose **General → Discord voice**. Glint includes its public application ID. If you use a custom development build, **Paste ID** can override the ID before you connect.
3. Select **Connect Discord**. Check the application name and permissions in Discord. Approve the prompt only if you recognize the app. Glint never asks for a Discord password, account token or client secret.
4. Join a voice channel. Check the room and speakers under **Manage**. Select **View voice activity** to preview the call, scroll to **Discord voice** in Glint or enable the side activity under **Islands**. You can minimize Discord and switch servers.
5. Click **Manage → Disconnect** to stop tracking and remove the saved refresh grant. To revoke access on Discord too, open **User Settings → Authorized Apps** in Discord and deauthorize the app. Disconnecting Glint leaves your call running.

| Connect | Connected example |
| --- | --- |
| ![Discord setup](docs/Island-Link.png) | ![Sample room and speaker](docs/Island-Connected.png) |

## What appears on screen

- The selected channel, participant list and speaking events come from Discord desktop RPC. The green outline follows each user ID, even when display names are identical.
- **Tracked time** counts from the first observation of the current channel. Click the green timer, enter the hours, minutes and seconds shown in Discord, then select **Sync now**. For 19 hours, 42 minutes and 44 seconds, enter `194244`. The label changes to **Synced timer**. This is a manual correction. An existing room may have started before you joined.
- The desktop RPC responses tested with Glint do not supply a room start time. The [Gateway Channel Info event](https://docs.discord.com/developers/events/gateway-events#channel-info) is a separate API. Glint uses desktop RPC without a bot.
- Glint writes a session fingerprint, start time and sync flag to `%LOCALAPPDATA%\Glint\voice-clock.json`. A matching Discord process, account and channel can restore the clock after a Glint restart. Leaving the channel, changing rooms, restarting Discord or disconnecting ends that continuity. Glint cannot observe a leave and rejoin of the same room while Glint is closed.
- **Behavior → Discord avatars** controls HTTPS requests to the Discord CDN for real user profiles, including Discord's default avatar if the account has no custom photo. Images are held in memory. Initials appear while an image loads or if it is unavailable. The row prioritizes active speakers and shows up to seven people.
- A Windows Discord alert can display a call participant's photo when exactly one current display name matches the full toast title. Name matching is approximate. It cannot verify sender identity. Other alerts show the application icon.

[Timer keypad](docs/Island-Sync.png)

## Public distribution

Discord lists both scopes as [partner restricted](https://docs.discord.com/developers/topics/oauth2). Its guidance directs developers to their Discord account representative. [Developer Support](https://support-dev.discord.com/hc/en-us/requests/new) can be asked for routing or eligibility. A support inquiry does not establish approval. The [RPC guide](https://docs.discord.com/developers/topics/rpc#authorize) describes the tester limit. Users still authorize access through Discord.

## Set up a build as the app owner

1. Use [Discord Developer Portal](https://discord.com/developers/applications) to create an application for Glint. Review the developer terms and choose the owning account or team. In **General Information** copy the public **Application ID**.
2. Enable **Public Client** under OAuth2. Add `http://127.0.0.1/callback` under **Redirects**, save and check the exact spelling. This is the [desktop redirect address](https://discord.com/developers/docs/discord-social-sdk/development-guides/account-linking-with-discord) for this build. Glint uses authorization code exchange with S256 PKCE. Public client mode also permits token refresh without a distributed secret. Glint uses desktop IPC and receives its authorization code through Discord. It does not run a local web server. Do not add arbitrary web origins or redirects.
3. Check the application tester list and invite your test account if needed. Accept the tester invite in Discord. Discord restricts the `rpc` and `rpc.voice.read` scopes. An application ID, bot installation, or tester invitation alone does not guarantee those permissions. Contact Discord regarding scope eligibility and approval before distributing the integration.
4. Enter the numeric application ID through **Paste ID** on a development machine. To use your own Discord application instead of the included Glint ID, set `GLINT_DISCORD_CLIENT_ID` to the public ID when building. Ship `DISCORD.md` and `docs` beside the executable. Ordinary users of a configured, approved build only need to authorize in Discord.
5. Test two speakers, a channel switch, a minimized Discord window, and disconnect. Never embed a client secret or provide a user account token.

## Troubleshooting

| Message | What to check |
| --- | --- |
| Application ID required | Obtain the application's numeric ID. An ordinary Discord account ID cannot be used here. |
| Open Discord desktop | Sign in to the Windows desktop client on the same Windows account. Glint checks the IPC server process and retries. |
| Approve in Discord | Bring the desktop app forward and review its prompt. |
| Check OAuth redirect settings | Add the desktop redirect above on the same application, save changes and reconnect. |
| Check Public Client in Discord | The app owner needs to enable Public Client under OAuth2. |
| Discord tester access required / Discord rejected the requested scopes | Verify that the app has permission for both scopes and the account has accepted its tester invitation. |
| OAuth exchange failed | Confirm the app configuration, HTTPS access to Discord, and public client settings. Try Reconnect. |
| Grant expired / Approval needed | Select Reconnect to authorize again. |

The access token stays in memory. A refresh token, when issued, is stored as a per-user Windows Credential Manager entry for the application ID. Disconnect removes that entry. Glint does not inspect Discord windows, read chat history or request microphone access.

[Desktop RPC](https://docs.discord.com/developers/topics/rpc) · [OAuth2 and scope restrictions](https://docs.discord.com/developers/topics/oauth2) · [Discord CDN](https://docs.discord.com/developers/reference#image-formatting)
