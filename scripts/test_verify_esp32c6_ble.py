"""Offline diagnostic discovery tests. Run via uv run --with bleak python3."""
import unittest
from types import SimpleNamespace
from unittest.mock import patch

import verify_esp32c6_ble as bridge


class DiscoveryTests(unittest.IsolatedAsyncioTestCase):
    async def discover(self, events):
        async def scan(matches, timeout):
            for address, name, services in events:
                device = SimpleNamespace(address=address)
                adv = SimpleNamespace(local_name=name, service_uuids=services, rssi=-50)
                if matches(device, adv):
                    return device
            return None

        with patch.object(bridge.BleakScanner, "find_device_by_filter", scan):
            return await bridge.find_bridge("aa")

    async def test_waits_for_scan_response(self):
        found = await self.discover([
            ("AA", bridge.NAME, []),
            ("AA", bridge.NAME, [bridge.SERVICE.upper()]),
        ])
        self.assertEqual(found.address, "AA")

    async def test_rejects_mismatched_address_name_or_service(self):
        with self.assertRaisesRegex(AssertionError, "No fresh"):
            await self.discover([
                ("BB", bridge.NAME, [bridge.SERVICE]),
                ("AA", "other", [bridge.SERVICE]),
                ("AA", bridge.NAME, [bridge.RX]),
            ])


if __name__ == "__main__":
    unittest.main()
