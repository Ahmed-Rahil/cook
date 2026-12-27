class Cook < Formula
  desc "Standalone Gen-Z programming language with a real bytecode VM and zero dependencies"
  homepage "https://ahmed-rahil.github.io/cook"
  url "https://github.com/Ahmed-Rahil/cook/archive/refs/tags/v1.0.1.tar.gz"
  sha256 "0c4cf8d59e66ee2fad31e6a99c259805f8a2616eea3431ea2da14e6d87f2b0c1"
  license "MIT"

  depends_on "rust" => :build

  def install
    system "cargo", "install", *std_cargo_args
  end

  test do
    assert_match "cook 1.0.1", shell_output("#{bin}/cook --version")
    assert_match "ate", shell_output("#{bin}/cook -e \"yap('ate')\"")
  end
end
