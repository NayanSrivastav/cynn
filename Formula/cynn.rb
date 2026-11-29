class Cynn < Formula
  desc "Codebase archaeology CLI & agent forensic primitive. Don't just blame it, trace its cynn."
  homepage "https://nayansrivastav.github.io/cynn/"
  version "0.2.6"
  license "MIT"

  on_macos do
    if Hardware::CPU.arm?
      url "https://github.com/NayanSrivastav/cynn/releases/download/v0.2.6/cynn-v0.2.6-aarch64-apple-darwin.tar.gz"
      sha256 "42ef4fbbe693f659e493eed9f4b66e6322212867f8d74f7ef8eae73ef5376d6f"

      def install
        bin.install "git-cynn" if File.exist?("git-cynn")
        bin.install "cynn" if File.exist?("cynn")
        bin.install_symlink bin/"cynn" => "git-cynn" unless File.exist?(bin/"git-cynn")
      end
    else
      url "https://github.com/NayanSrivastav/cynn/archive/refs/tags/v0.2.6.tar.gz"
      sha256 "b155d8494c0413d2103998ec9765ca06a69385d5efee707c9f997dce9a021786"
      depends_on "rust" => :build

      def install
        system "cargo", "install", *std_cargo_args
      end
    end
  end

  on_linux do
    url "https://github.com/NayanSrivastav/cynn/archive/refs/tags/v0.2.6.tar.gz"
    sha256 "b155d8494c0413d2103998ec9765ca06a69385d5efee707c9f997dce9a021786"
    depends_on "rust" => :build

    def install
      system "cargo", "install", *std_cargo_args
    end
  end

  test do
    system "#{bin}/cynn", "--version"
    system "#{bin}/git-cynn", "--version"
  end
end
