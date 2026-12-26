class Cook < Formula
  desc "Standalone Gen-Z programming language with a real bytecode VM and zero dependencies"
  homepage "https://ahmed-rahil.github.io/cook"
  url "https://github.com/Ahmed-Rahil/cook/archive/refs/tags/v1.0.0.tar.gz"
  sha256 "REPLACE_WITH_RELEASE_TARBALL_SHA256"
  license "MIT"

  depends_on "rust" => :build

  def install
    system "cargo", "install", *std_cargo_args
  end

  test do
    assert_match "cook 1.0.0", shell_output("#{bin}/cook --version")
    assert_match "ate", shell_output("#{bin}/cook -e \"yap('ate')\"")
  end
end
