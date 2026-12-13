import importlib.util
from pathlib import Path
import tempfile
import unittest
from unittest.mock import patch

spec = importlib.util.spec_from_file_location("provision", Path(__file__).parents[1] / "provision.py")
provision = importlib.util.module_from_spec(spec)
spec.loader.exec_module(provision)


class ProvisionTests(unittest.TestCase):
    def test_rejects_invalid_toml_before_running_generator(self):
        with tempfile.TemporaryDirectory() as directory:
            directory = Path(directory)
            source = directory / "input"
            source.write_text('WIFI_PASSWORD = "unterminated')
            with patch.object(provision.subprocess, "run") as run:
                with self.assertRaises(ValueError):
                    provision.generate(source, directory / "out", directory)
                run.assert_not_called()

    def test_private_output_and_source_untouched(self):
        with tempfile.TemporaryDirectory() as directory:
            directory = Path(directory)
            source = directory / "input"
            original = b'WIFI_SSID = "test-only"\n'
            source.write_bytes(original)
            tool = directory / "components/nvs_flash/nvs_partition_generator/nvs_partition_gen.py"
            tool.parent.mkdir(parents=True)
            tool.touch()
            output = directory / "output"

            def generate(command, **kwargs):
                self.assertTrue(kwargs["capture_output"])
                Path(command[-2]).write_bytes(b"private image")

            with patch.object(provision.subprocess, "run", side_effect=generate):
                provision.generate(source, output, directory)
            self.assertEqual(output.read_bytes(), b"private image")
            self.assertEqual(output.stat().st_mode & 0o777, 0o600)
            self.assertEqual(source.read_bytes(), original)
            with self.assertRaises(ValueError):
                provision.generate(source, output, directory)
            self.assertEqual(output.read_bytes(), b"private image")

    def test_rejects_oversized_configuration(self):
        with tempfile.TemporaryDirectory() as directory:
            directory = Path(directory)
            source = directory / "input"
            source.write_bytes(b"#" * 60001)
            with self.assertRaises(ValueError):
                provision.generate(source, directory / "out", directory)


if __name__ == "__main__":
    unittest.main()
