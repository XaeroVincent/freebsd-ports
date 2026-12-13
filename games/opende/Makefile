PORTNAME=	opende
DISTVERSION=	1.0.6
CATEGORIES=	games

MAINTAINER=	tmp386@live.com
COMMENT=	Open source reimplementation of the Deus Ex engine and UnrealEd
WWW=		https://github.com/jarmitage99/OpenDE

LICENSE=	MIT
LICENSE_FILE=	${WRKSRC}/LICENSE

USES=		cmake gl localbase sdl xorg

USE_GITHUB=	yes
GH_ACCOUNT=	jarmitage99
GH_PROJECT=	OpenDE

USE_GL=		gl
USE_SDL=	sdl2
USE_XORG=	x11

CMAKE_ARGS=	-DDEUSEX_GAME_DATA=${DATADIR}
CMAKE_ON=	SKIP_QA SKIP_UT

DESKTOP_ENTRIES+=	"Deus Ex (OpenDE)" \
			"Open source reimplementation of the Deus Ex engine" \
			"${PREFIX}/share/pixmaps/${PORTNAME}.png" \
			"${PORTNAME}" \
			"Game;ActionGame;" \
			${FALSE}

DESKTOP_ENTRIES+=	"Deus Ex UnrealEd (OpenDE)" \
			"Open source reimplementation of UnrealEd" \
			"${PREFIX}/share/pixmaps/${PORTNAME}.png" \
			"${PORTNAME}-editor" \
			"Game;ActionGame;" \
			${FALSE}

do-install:
	${MKDIR} ${STAGEDIR}${DATADIR} ${STAGEDIR}${PREFIX}/share/pixmaps
	${INSTALL_PROGRAM} ${BUILD_WRKSRC}/bin/deusex ${STAGEDIR}${PREFIX}/bin/opende
	${INSTALL_PROGRAM} ${BUILD_WRKSRC}/bin/deused ${STAGEDIR}${PREFIX}/bin/opende-editor
	${INSTALL_PROGRAM} ${BUILD_WRKSRC}/bin/ucc ${STAGEDIR}${PREFIX}/bin/opende-ucc
	${INSTALL_DATA} ${WRKSRC}/dist/io.github.jarmitage99.DeusEx.png \
	${STAGEDIR}${PREFIX}/share/pixmaps/${PORTNAME}.png

.include <bsd.port.mk>
