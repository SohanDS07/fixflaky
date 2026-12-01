import socket
import time
import unittest


class TestPortCollisionRace(unittest.TestCase):
    def test_ephemeral_server_binds_hardcoded_port(self):
        srv = socket.socket(socket.AF_INET, socket.SOCK_STREAM)
        try:
            srv.bind(("127.0.0.1", 18923))
            srv.listen(1)
            time.sleep(0.05)
            self.assertEqual(srv.getsockname()[1], 18923)
        finally:
            srv.close()


if __name__ == "__main__":
    unittest.main()
