/*
 * Copyright (c) 2026-2027. caoccao.com Sam Cao
 *
 * Licensed under the Apache License, Version 2.0 (the "License");
 * you may not use this file except in compliance with the License.
 * You may obtain a copy of the License at
 *
 *     http://www.apache.org/licenses/LICENSE-2.0
 *
 * Unless required by applicable law or agreed to in writing, software
 * distributed under the License is distributed on an "AS IS" BASIS,
 * WITHOUT WARRANTIES OR CONDITIONS OF ANY KIND, either express or implied.
 * See the License for the specific language governing permissions and
 * limitations under the License.
 */

package com.caoccao.swc4j.compiler.jdk17.ast.expr;

import com.caoccao.swc4j.ast.clazz.Swc4jAstPrivateName;
import com.caoccao.swc4j.ast.expr.Swc4jAstIdent;
import com.caoccao.swc4j.ast.expr.Swc4jAstMemberExpr;
import com.caoccao.swc4j.ast.expr.Swc4jAstTaggedTpl;
import com.caoccao.swc4j.ast.interfaces.ISwc4jAstExpr;
import com.caoccao.swc4j.ast.miscs.Swc4jAstTplElement;
import com.caoccao.swc4j.compiler.ByteCodeCompiler;
import com.caoccao.swc4j.compiler.asm.ClassWriter;
import com.caoccao.swc4j.compiler.asm.CodeBuilder;
import com.caoccao.swc4j.compiler.constants.ConstantJavaType;
import com.caoccao.swc4j.compiler.jdk17.Argument;
import com.caoccao.swc4j.compiler.jdk17.GenericTypeInfo;
import com.caoccao.swc4j.compiler.jdk17.MemberResolver;
import com.caoccao.swc4j.compiler.jdk17.ReturnTypeInfo;
import com.caoccao.swc4j.compiler.jdk17.ast.BaseAstProcessor;
import com.caoccao.swc4j.compiler.jdk17.ast.utils.AstUtils;
import com.caoccao.swc4j.compiler.jdk17.ast.utils.CallUtils;
import com.caoccao.swc4j.compiler.jdk17.ast.utils.ValueLocation;
import com.caoccao.swc4j.compiler.memory.MethodInfo;
import com.caoccao.swc4j.compiler.utils.ScoreUtils;
import com.caoccao.swc4j.compiler.utils.TypeConversionUtils;
import com.caoccao.swc4j.exceptions.Swc4jByteCodeCompilerException;

import java.util.ArrayList;
import java.util.List;
import java.util.Map;

/**
 * Generator for tagged template literals.
 * <p>
 * Compiles tagged templates (e.g., {@code tag`Hello ${name}!`}) to method calls
 * where the tag function receives a String[] of template strings followed by
 * the interpolated expression values as individual arguments.
 * <p>
 * {@code this.tag`Hello ${name}!`} compiles to {@code this.tag($tpl$0, name)}
 * where {@code $tpl$0} is a cached static final String[] field initialized in {@code <clinit>}.
 * <p>
 * Template caching improves performance by creating the quasis String[] once at class
 * load time instead of on every method invocation. Each source site has its own identity.
 */
public final class TaggedTemplateLiteralProcessor extends BaseAstProcessor<Swc4jAstTaggedTpl> {
    private static final String TEMPLATE_STRINGS_ARRAY =
            ConstantJavaType.LCOM_CAOCCAO_SWC4J_COMPILER_JDK17_AST_UTILS_TEMPLATE_STRINGS_ARRAY;

    /**
     * Constructs a new TaggedTemplateLiteralProcessor.
     *
     * @param compiler the bytecode compiler instance
     */
    public TaggedTemplateLiteralProcessor(ByteCodeCompiler compiler) {
        super(compiler);
    }

    /**
     * Find the tag function, whose first parameter takes the strings of the template.
     */
    private Tag findTagFunction(Swc4jAstTaggedTpl taggedTpl) throws Swc4jByteCodeCompilerException {
        ISwc4jAstExpr tag = taggedTpl.getTag();
        List<Argument> args = new ArrayList<>();
        args.add(Argument.ofType(TEMPLATE_STRINGS_ARRAY));
        for (ISwc4jAstExpr expr : taggedTpl.getTpl().getExprs()) {
            args.add(CallUtils.inferArgument(compiler, expr));
        }
        String name = tag instanceof Swc4jAstMemberExpr memberExpr
                ? compiler.getTypeResolver().extractMemberExprPropName(memberExpr)
                : tag instanceof Swc4jAstIdent ident ? ident.getSym() : null;
        if (name != null && (tag instanceof Swc4jAstMemberExpr || compiler.getTypeResolver().getVariableType(name) == null)) {
            for (String stringsType : List.of(TEMPLATE_STRINGS_ARRAY, ConstantJavaType.ARRAY_LJAVA_LANG_STRING,
                    ConstantJavaType.LJAVA_UTIL_LIST)) {
                args.set(0, Argument.ofType(stringsType));
                MemberResolver.ResolvedMethod method;
                GenericTypeInfo.ElementType receiver = null;
                if (tag instanceof Swc4jAstMemberExpr memberExpr) {
                    if (ValueLocation.getClassReference(compiler, memberExpr.getObj()) == null) {
                        receiver = compiler.getTypeResolver().inferElementType(memberExpr.getObj());
                    }
                    String memberName = memberExpr.getProp() instanceof Swc4jAstPrivateName
                            ? MemberResolver.getPrivateName(name) : name;
                    method = compiler.getMemberResolver().findMethod(taggedTpl, getOwner(taggedTpl, memberExpr),
                            memberName, args, receiver == null ? null : receiver.type());
                } else {
                    method = CallUtils.findFunction(compiler, taggedTpl, name, args);
                }
                if (method != null && acceptsTemplate(method.methodInfo())) {
                    return new Tag(method, args, CallUtils.getTypeArguments(
                            compiler, receiver, method, taggedTpl.getTypeParams(), args), null);
                }
            }
        }
        GenericTypeInfo.ElementType type = compiler.getTypeResolver().inferElementType(tag);
        String owner = TypeConversionUtils.isObjectDescriptor(type.type())
                ? TypeConversionUtils.descriptorToInternalName(type.type()) : null;
        var sam = owner == null ? null : compiler.getMemory().getScopedFunctionalInterfaceRegistry().getSamMethodInfo(owner);
        if (sam != null) {
            MethodInfo method = new MethodInfo(sam.methodName(), sam.methodDescriptor(), sam.returnType(), false, sam.isVarArgs());
            if (acceptsTemplate(method) && (sam.isVarArgs() ? args.size() >= sam.paramTypes().size() - 1
                    : args.size() == sam.paramTypes().size())) {
                return new Tag(new MemberResolver.ResolvedMethod(owner, method, true), args, Map.of(), type);
            }
        }
        throw new Swc4jByteCodeCompilerException(getSourceCode(), taggedTpl,
                "Tag function not found: " + AstUtils.getSourceText(compiler, tag) + " with argument types " + args);
    }

    private boolean acceptsTemplate(MethodInfo method) {
        List<String> types = ScoreUtils.parseParameterDescriptors(method.descriptor());
        return !types.isEmpty() && (ConstantJavaType.ARRAY_LJAVA_LANG_STRING.equals(types.get(0))
                || ConstantJavaType.LJAVA_UTIL_LIST.equals(types.get(0))
                || ConstantJavaType.LJAVA_LANG_OBJECT.equals(types.get(0))
                || TEMPLATE_STRINGS_ARRAY.equals(types.get(0)));
    }

    @Override
    public void generate(
            CodeBuilder code,
            ClassWriter classWriter,
            Swc4jAstTaggedTpl taggedTpl,
            ReturnTypeInfo returnTypeInfo) throws Swc4jByteCodeCompilerException {
        var cp = classWriter.getConstantPool();
        Tag tag = findTagFunction(taggedTpl);
        MemberResolver.ResolvedMethod method = tag.method;
        MethodInfo methodInfo = method.methodInfo();
        if (tag.function != null) {
            compiler.getExpressionProcessor().generateValue(code, classWriter, taggedTpl.getTag(), tag.function.type());
        } else if (!methodInfo.isStatic()) {
            Swc4jAstMemberExpr memberExpr = (Swc4jAstMemberExpr) taggedTpl.getTag();
            if (ValueLocation.getClassReference(compiler, memberExpr.getObj()) != null) {
                throw new Swc4jByteCodeCompilerException(getSourceCode(), taggedTpl,
                        "Tag function is not static: " + methodInfo.methodName());
            }
            compiler.getExpressionProcessor().generateValue(code, classWriter, memberExpr.getObj(), null);
        }
        List<String> paramTypes = ScoreUtils.parseParameterDescriptors(methodInfo.descriptor());
        boolean isRaw = !ConstantJavaType.ARRAY_LJAVA_LANG_STRING.equals(paramTypes.get(0));
        // The class around the template has the fields, also if the template is in an arrow function
        code.getstatic(cp.addFieldRef(
                compiler.getMemory().getCompilationContext().getLexicalClassInternalName(),
                registerQuasisInCache(taggedTpl) + (isRaw ? "$raw" : ""),
                isRaw ? TEMPLATE_STRINGS_ARRAY : ConstantJavaType.ARRAY_LJAVA_LANG_STRING));
        CallUtils.generateCall(compiler, code, classWriter, taggedTpl, tag.args, method, tag.types);
    }

    private String getOwner(Swc4jAstTaggedTpl taggedTpl, Swc4jAstMemberExpr memberExpr) throws Swc4jByteCodeCompilerException {
        String classInternalName = ValueLocation.getClassReference(compiler, memberExpr.getObj());
        if (classInternalName != null) {
            return classInternalName;
        }
        String objType = compiler.getTypeResolver().inferTypeFromExpr(memberExpr.getObj());
        if (!TypeConversionUtils.isObjectDescriptor(objType)) {
            throw new Swc4jByteCodeCompilerException(getSourceCode(), taggedTpl,
                    "Cannot infer object type for tagged template tag: " + objType);
        }
        return TypeConversionUtils.descriptorToInternalName(objType);
    }

    /**
     * Infer the type of a tagged template, which is the result of the tag function.
     *
     * @param taggedTpl the tagged template
     * @return the type
     * @throws Swc4jByteCodeCompilerException the swc4j byte code compiler exception
     */
    public GenericTypeInfo.ElementType inferElementType(Swc4jAstTaggedTpl taggedTpl)
            throws Swc4jByteCodeCompilerException {
        Tag tag = findTagFunction(taggedTpl);
        return tag.function == null ? tag.method.methodInfo().getReturnElementType().substitute(tag.types)
                : compiler.getCallExpressionProcessor().getFunctionalInterfaceProcessor().getReturnElementType(tag.function);
    }

    /**
     * Extract cooked and raw strings from quasis and register in the cache.
     *
     * @param site the template site
     * @return the cache field name
     */
    private String registerQuasisInCache(Swc4jAstTaggedTpl site) {
        List<Swc4jAstTplElement> quasis = site.getTpl().getQuasis();
        // Extract cooked and raw strings
        List<String> cookedStrings = new ArrayList<>(quasis.size());
        List<String> rawStrings = new ArrayList<>(quasis.size());
        for (Swc4jAstTplElement quasi : quasis) {
            cookedStrings.add(quasi.getCooked().orElse(quasi.getRaw()));
            rawStrings.add(quasi.getRaw());
        }

        // Get or create cached field in the current scope
        return compiler.getMemory().getScopedTemplateCacheRegistry()
                .getOrCreateCache(site, cookedStrings, rawStrings);
    }

    private record Tag(MemberResolver.ResolvedMethod method, List<Argument> args,
                       Map<Object, GenericTypeInfo.ElementType> types, GenericTypeInfo.ElementType function) {
    }
}
