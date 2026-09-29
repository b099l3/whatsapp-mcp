// Launch the adjacent signed reader with its own macOS privacy responsibility.
// Chromium uses the same libSystem spawn attribute for independent helpers:
// https://chromium.googlesource.com/chromium/src/base/+/master/process/launch_mac.cc
#include <dlfcn.h>
#include <errno.h>
#include <limits.h>
#include <spawn.h>
#include <stdio.h>
#include <stdlib.h>
#include <string.h>
#include <unistd.h>
#include <sys/wait.h>
#include <signal.h>
extern char **environ;

static volatile sig_atomic_t child_pid;
static void forward(int sig) { if (child_pid > 0) kill(child_pid, sig); }

int main(int argc, char **argv) {
    char path[PATH_MAX];
    if (!realpath(argv[0], path)) { perror("launcher path"); return 1; }
    char *name = strrchr(path, '/');
    if (!name || (size_t)(name - path) + sizeof("/whatsapp-mcp") > sizeof(path)) return 1;
    strcpy(name, "/whatsapp-mcp");
    int (*disclaim)(posix_spawnattr_t *, int) = dlsym(RTLD_DEFAULT, "responsibility_spawnattrs_setdisclaim");
    if (!disclaim) { fputs("macOS independent launch API unavailable\n", stderr); return 1; }
    posix_spawnattr_t attrs;
    int rc = posix_spawnattr_init(&attrs);
    if (rc) { fprintf(stderr, "spawn initialization: %s\n", strerror(rc)); return 1; }
    rc = disclaim(&attrs, 1);
    signal(SIGTERM, forward);
    signal(SIGINT, forward);
    signal(SIGHUP, forward);
    if (!rc) {
        argv[0] = path;
        pid_t pid;
        rc = posix_spawn(&pid, path, NULL, &attrs, argv, environ);
        if (!rc) {
            child_pid = pid;
            posix_spawnattr_destroy(&attrs);
            int status;
            while (waitpid(pid, &status, 0) < 0) {
                if (errno != EINTR) { perror("waitpid"); return 1; }
            }
            return WIFEXITED(status) ? WEXITSTATUS(status) : 128 + WTERMSIG(status);
        }
    }
    posix_spawnattr_destroy(&attrs);
    fprintf(stderr, "independent WhatsApp launch: %s\n", strerror(rc));
    (void)argc;
    return 1;
}
