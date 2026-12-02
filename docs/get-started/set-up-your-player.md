# Set up your player

The setup runs on your phone. The player shows QR codes; you scan
them, pick your WiFi and sign in to Music Assistant. No keyboard,
no accounts on the player, nothing to edit on the SD card.

1. **Power the player on.** After a moment the screen shows a
   WiFi QR code — the player has opened its own hotspot.
2. **Scan the QR code with your phone camera.** Your phone joins
   the hotspot (it is called `mestro-XXXX`, with the same four
   letters as on the screen) and the setup page opens by itself.
   Nothing happens? Join the hotspot `mestro-XXXX` in your
   phone's WiFi settings, then open `mestro.setup` in the
   browser.
3. **Pick your WiFi** from the list and type its password, then
   tap *Join*. This can take up to 45 seconds. If your phone
   drops off the hotspot during that, the join probably worked
   anyway.
4. **Connect your phone back to your WiFi.** The player joins
   your network too, and the screen now shows a second QR code.
5. **Scan the new QR code.** It opens the player's web app and
   pairs your phone with the player. You can also open the
   address printed under the code and type the 8-character PIN
   from the screen.
6. **Enter your Music Assistant.** The page asks for the address
   of your server (something like `http://ma.local:8095`), then
   your Music Assistant username and password — or, instead of
   the password, a token from Music Assistant under
   *Settings → Profile*.
7. **Pick the player** this screen should control. Your player is
   in the list under its own name (`MESTRO-XXXX`, like the
   hotspot); you can point the screen at any other Music
   Assistant player too.
8. **Done.** The player connects on its own — you can close the
   window once it says so. The screen switches to its home view.

If the player ever loses its network, it opens the hotspot again
by itself and keeps retrying your WiFi every two minutes — see
[it lost WiFi](../help/troubleshooting.md#it-lost-wifi).

Details for the curious: [the setup wizard](../development/setup-wizard.md).
