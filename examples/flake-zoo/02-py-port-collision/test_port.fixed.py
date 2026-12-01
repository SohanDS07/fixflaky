import socket
import time
import unittest


class TestPortCollisionRace(unittest.TestCase):
    def test_ephemeral_server_binds_hardcoded_port(self):
        # Proper fix: bind port 0 so the OS assigns a free ephemeral port per worker.
        srv = socket.socket(socket.AF_INET, socket.SOCK_STREAM)
        try:
            srv.bind(("127.0.0.1", 0))
            srv.listen(1)
            time.sleep(0.05)
            self.assertGreater(srv.getsockname()[1], 0)
        finally:
            srv.close()


if __name__ == "__main__":
    unittest.main()
