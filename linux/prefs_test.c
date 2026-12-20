/* Private XDG root. No actual recorder, audio session or display needed. */
#include "kz.h"
#include <assert.h>
#include <fcntl.h>
#include <glib.h>
#include <string.h>
#include <sys/file.h>
#include <sys/stat.h>
#include <unistd.h>

static void rejected(const char *file, const char *contents) {
    RecPrefs p;
    assert(g_file_set_contents(file,contents,-1,NULL));
    assert(rec_load(&p) && rec_save(&p));
    assert(!p.gif && p.fps[0]==30 && !*p.playback && !*p.mic);
    g_autofree char *kept=NULL;
    assert(g_file_get_contents(file,&kept,NULL,NULL) && !strcmp(kept,contents));
}

int main(void) {
    g_autofree char *base=g_dir_make_tmp("kirizen-prefs-XXXXXX",NULL);
    assert(base && g_setenv("XDG_CONFIG_HOME",base,TRUE));
    assert(!strcmp(g_get_user_config_dir(),base));
    g_autofree char *dir=g_build_filename(base,"kirizen",NULL);
    g_autofree char *file=g_build_filename(dir,"recorder.ini",NULL);
    g_autofree char *extra=g_build_filename(dir,"extra",NULL);
    RecPrefs p;
    assert(!rec_load(&p) && rec_valid(&p));
    assert(access(dir,F_OK) && !*p.playback && !*p.mic && p.countdown==3);
    assert(!p.gif && p.fps[0]==30 && p.fps[1]==10 && p.seconds[0]==300 && p.seconds[1]==10);
    assert(p.kbps==8000 && p.gain[0]==100 && p.gain[1]==100);
    p.gif=1;
    p.fps[0]=60;
    p.fps[1]=15;
    p.seconds[0]=7200;
    p.seconds[1]=30;
    p.height[0]=2160;
    p.height[1]=480;
    p.cursor[0]=1;
    p.gain[0]=0;
    p.gain[1]=200;
    p.countdown=30;
    p.kbps=50000;
    strcpy(p.playback,"sink.monitor");
    strcpy(p.mic,"source.fixture");
    strcpy(p.pause_key,"<Control><Shift>F4");
    strcpy(p.stop_key,"<Alt><Shift>F5");
    assert(!rec_save(&p));
    struct stat s;
    assert(!stat(file,&s) && !(s.st_mode&0077));
    RecPrefs loaded;
    assert(!rec_load(&loaded) && loaded.gif && loaded.kbps==50000 && loaded.countdown==30);
    for (int i=0; i<2; ++i)
        assert(loaded.fps[i]==p.fps[i] && loaded.seconds[i]==p.seconds[i] &&
               loaded.height[i]==p.height[i] && loaded.cursor[i]==p.cursor[i] &&
               loaded.gain[i]==p.gain[i]);
    assert(!strcmp(p.playback,loaded.playback) && !strcmp(p.mic,loaded.mic) &&
           !strcmp(p.pause_key,loaded.pause_key) && !strcmp(p.stop_key,loaded.stop_key));
    loaded.gif=0;
    assert(!rec_save(&loaded) && !rec_save(&p));
    loaded=p;
    loaded.height[1]=1080;
    assert(rec_save(&loaded));
    loaded=p;
    loaded.fps[0]=25;
    assert(rec_save(&loaded));
    loaded=p;
    strcpy(loaded.stop_key,"<Shift><Ctrl>f4");
    assert(rec_save(&loaded));
    loaded=p;
    strcpy(loaded.playback,"@DEFAULT_SOURCE@");
    assert(rec_save(&loaded));
    memset(loaded.playback,'X',sizeof loaded.playback);
    assert(rec_save(&loaded));
    int lock=open(dir,O_RDONLY|O_DIRECTORY);
    assert(lock>=0 && !flock(lock,LOCK_EX|LOCK_NB));
    assert(rec_save(&p) && !close(lock));
    g_autofree char *saved=NULL;
    assert(g_file_get_contents(file,&saved,NULL,NULL));
    assert(!strstr(saved,"consent") && !strstr(saved,"enabled"));
    g_autofree char *changed=g_strconcat(saved,"# changed by another writer\n",NULL);
    assert(g_file_set_contents(file,changed,-1,NULL) && rec_save(&p));
    assert(!rec_load(&loaded) && !rec_save(&loaded));
    rejected(file,"[Recorder]\nversion=1\n");
    g_autofree char *duplicate=g_strconcat(saved,"mic=other\n",NULL);
    rejected(file,duplicate);
    g_autofree char *unknown=g_strconcat(saved,"mic_enabled=1\n",NULL);
    rejected(file,unknown);
    char *version=strstr(saved,"version=1");
    assert(version);
    version[8]='2';
    rejected(file,saved);
    version[8]='1';
    char *rate=strstr(saved,"mp4_fps=60");
    assert(rate);
    memcpy(rate+8,"61",2);
    rejected(file,saved);
    memcpy(rate+8,"60",2);
    assert(g_file_set_contents(file,saved,-1,NULL) && !rec_load(&loaded));
    assert(!link(file,extra) && rec_load(&loaded) && rec_save(&p));
    assert(!unlink(file) && !symlink(extra,file) && rec_load(&loaded) && rec_save(&p));
    assert(!unlink(extra) && !unlink(file) && !rmdir(dir) && !rmdir(base));
    g_print("recording preferences: defaults, formats, limits, hint IDs, stale writes and unsafe files OK\n");
    return 0;
}
