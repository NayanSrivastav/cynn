class Cynn < Formula
  desc "Codebase archaeology CLI & agent forensic primitive. Don't just blame it, trace its cynn."
  homepage "https://nayansrivastav.github.io/cynn/"
  version "0.2.5"
  license "MIT"

  on_macos do
    if Hardware::CPU.arm?
      url "https://github.com/NayanSrivastav/cynn/releases/download/v0.2.5/cynn-v0.2.5-aarch64-apple-darwin.tar.gz"
      sha256 "a232b2a091784df1af43929d48d2745cb8bcfa3f2d74027b996900796112dba3"

      def install
        bin.install "git-cynn" if File.exist?("git-cynn")
        bin.install "cynn" if File.exist?("cynn")
        bin.install_symlink bin/"cynn" => "git-cynn" unless File.exist?(bin/"git-cynn")
      end
    else
      url "https://github.com/NayanSrivastav/cynn/archive/refs/tags/v0.2.5.tar.gz"
      sha256 "f74cd659ced7a97e807a8d390a5682df085b7d58a8b707db78ea744aab0e19a6"
      depends_on "rust" => :build

      def install
        system "cargo", "install", *std_cargo_args
      end
    end
  end

  on_linux do
    url "https://github.com/NayanSrivastav/cynn/archive/refs/tags/v0.2.5.tar.gz"
    sha256 "f74cd659ced7a97e807a8d390a5682df085b7d58a8b707db78ea744aab0e19a6"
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
