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

package com.caoccao.swc4j.compiler.jdk17.ast.utils;

import com.caoccao.swc4j.ast.expr.Swc4jAstArrowExpr;
import com.caoccao.swc4j.ast.expr.Swc4jAstExprOrSpread;
import com.caoccao.swc4j.ast.expr.Swc4jAstFnExpr;
import com.caoccao.swc4j.ast.interfaces.ISwc4jAst;
import com.caoccao.swc4j.ast.interfaces.ISwc4jAstExpr;
import com.caoccao.swc4j.compiler.ByteCodeCompiler;
import com.caoccao.swc4j.compiler.asm.ClassWriter;
import com.caoccao.swc4j.compiler.asm.CodeBuilder;
import com.caoccao.swc4j.compiler.constants.ConstantJavaMethod;
import com.caoccao.swc4j.compiler.constants.ConstantJavaType;
import com.caoccao.swc4j.compiler.jdk17.MemberResolver;
import com.caoccao.swc4j.compiler.memory.MethodInfo;
import com.caoccao.swc4j.compiler.utils.ScoreUtils;
import com.caoccao.swc4j.compiler.utils.TypeConversionUtils;
import com.caoccao.swc4j.exceptions.Swc4jByteCodeCompilerException;

import java.util.ArrayList;
import java.util.List;

/**
 * The parts that all calls of methods, constructors and functions share: the types of the arguments decide which
 * method is called, and the parameters of that method decide the types of the generated arguments.
 */
public final class CallUtils {
    private CallUtils() {
    }

    /**
     * Find the constructor for a call.
     *
     * @param compiler the compiler
     * @param ast      the AST node to report an error at
     * @param owner    the internal name of the class
     * @param args     the arguments
     * @param argTypes the types of the arguments
     * @return the constructor. If only the runtime knows the class, it takes the arguments as they are.
     * @throws Swc4jByteCodeCompilerException if the class has no such constructor
     */
    public static MemberResolver.ResolvedMethod findConstructor(
            ByteCodeCompiler compiler,
            ISwc4jAst ast,
            String owner,
            List<Swc4jAstExprOrSpread> args,
            List<String> argTypes) throws Swc4jByteCodeCompilerException {
        MemberResolver.ResolvedMethod constructor = compiler.getMemberResolver().findConstructor(ast, owner, argTypes);
        if (constructor != null) {
            return constructor;
        }
        if (ClassHierarchyUtils.isKnown(compiler, owner)) {
            throw new Swc4jByteCodeCompilerException(compiler.getMemory().getScopedSourceCode().getSourceCode(), ast,
                    "Constructor not found: " + owner.replace('/', '.') + " with argument types " + argTypes);
        }
        StringBuilder descriptor = new StringBuilder("(");
        for (Swc4jAstExprOrSpread arg : args) {
            String argType = compiler.getTypeResolver().inferTypeFromExpr(arg.getExpr());
            descriptor.append(argType == null ? ConstantJavaType.LJAVA_LANG_OBJECT : argType);
        }
        return new MemberResolver.ResolvedMethod(owner, new MethodInfo(
                ConstantJavaMethod.METHOD_INIT, descriptor.append(")V").toString(),
                ConstantJavaType.ABBR_VOID, false, false), false);
    }

    /**
     * Find the standalone function that a name refers to.
     *
     * @param compiler the compiler
     * @param ast      the AST node to report an error at
     * @param name     the name of the function
     * @param argTypes the types of the arguments
     * @return the function, or null if there is none with the name that takes the arguments
     * @throws Swc4jByteCodeCompilerException if a type is unknown
     */
    public static MemberResolver.ResolvedMethod findFunction(
            ByteCodeCompiler compiler, ISwc4jAst ast, String name, List<String> argTypes)
            throws Swc4jByteCodeCompilerException {
        String owner = getFunctionOwner(compiler, name);
        return owner == null ? null : compiler.getMemberResolver().findMethod(ast, owner, name, argTypes);
    }

    /**
     * Generate the arguments of a call.
     *
     * @param compiler    the compiler
     * @param code        the code builder
     * @param classWriter the class writer
     * @param args        the arguments
     * @param argTypes    the types of the arguments
     * @param methodInfo  the method
     * @throws Swc4jByteCodeCompilerException if an argument cannot be generated
     */
    public static void generateArguments(
            ByteCodeCompiler compiler,
            CodeBuilder code,
            ClassWriter classWriter,
            List<Swc4jAstExprOrSpread> args,
            List<String> argTypes,
            MethodInfo methodInfo) throws Swc4jByteCodeCompilerException {
        List<String> paramTypes = ScoreUtils.parseParameterDescriptors(methodInfo.descriptor());
        int fixedCount = paramTypes.size();
        if (methodInfo.isVarArgs()) {
            String arrayType = paramTypes.get(paramTypes.size() - 1);
            boolean isArrayPassed = args.size() == paramTypes.size() && (
                    CodeBuilder.TYPE_NULL.equals(argTypes.get(args.size() - 1))
                            || ClassHierarchyUtils.isAssignable(compiler, argTypes.get(args.size() - 1), arrayType));
            if (!isArrayPassed) {
                fixedCount--;
            }
        }
        for (int i = 0; i < fixedCount; i++) {
            compiler.getExpressionProcessor().generateValue(code, classWriter, args.get(i).getExpr(), paramTypes.get(i));
        }
        if (fixedCount < paramTypes.size()) {
            CodeGeneratorUtils.generateVarargsArray(compiler, code, classWriter, getExprs(args), fixedCount,
                    TypeConversionUtils.getArrayElementType(paramTypes.get(fixedCount)));
        }
    }

    /**
     * Generate the arguments of a call and the call itself. The receiver, if there is one, is on the stack.
     *
     * @param compiler    the compiler
     * @param code        the code builder
     * @param classWriter the class writer
     * @param args        the arguments
     * @param argTypes    the types of the arguments
     * @param method      the method
     * @throws Swc4jByteCodeCompilerException if an argument cannot be generated
     */
    public static void generateCall(
            ByteCodeCompiler compiler,
            CodeBuilder code,
            ClassWriter classWriter,
            List<Swc4jAstExprOrSpread> args,
            List<String> argTypes,
            MemberResolver.ResolvedMethod method) throws Swc4jByteCodeCompilerException {
        MethodInfo methodInfo = method.methodInfo();
        generateArguments(compiler, code, classWriter, args, argTypes, methodInfo);
        var cp = classWriter.getConstantPool();
        String owner = method.owner();
        String name = methodInfo.methodName();
        String descriptor = methodInfo.descriptor();
        if (methodInfo.isStatic()) {
            code.invokestatic(method.isInterface()
                    ? cp.addInterfaceMethodRef(owner, name, descriptor)
                    : cp.addMethodRef(owner, name, descriptor));
        } else if (ConstantJavaMethod.METHOD_INIT.equals(name)) {
            code.invokespecial(cp.addMethodRef(owner, name, descriptor));
        } else if (method.isInterface()) {
            generateInterfaceCall(code, classWriter, owner, name, descriptor);
        } else {
            code.invokevirtual(cp.addMethodRef(owner, name, descriptor));
        }
    }

    /**
     * Generate a call of an interface method, whose receiver and arguments are on the stack.
     *
     * @param code        the code builder
     * @param classWriter the class writer
     * @param owner       the internal name of the interface
     * @param name        the method name
     * @param descriptor  the method descriptor
     */
    public static void generateInterfaceCall(
            CodeBuilder code, ClassWriter classWriter, String owner, String name, String descriptor) {
        int slotCount = 1; // The receiver
        for (String paramType : ScoreUtils.parseParameterDescriptors(descriptor)) {
            slotCount += CodeGeneratorUtils.getSlotSize(paramType);
        }
        code.invokeinterface(classWriter.getConstantPool().addInterfaceMethodRef(owner, name, descriptor), slotCount);
    }

    /**
     * Get the expressions of arguments.
     *
     * @param args the arguments
     * @return the expressions
     */
    public static List<ISwc4jAstExpr> getExprs(List<Swc4jAstExprOrSpread> args) {
        return args.stream().map(Swc4jAstExprOrSpread::getExpr).toList();
    }

    private static String getFunctionOwner(ByteCodeCompiler compiler, String name) {
        var registry = compiler.getMemory().getScopedStandaloneFunctionRegistry();
        String packageName = compiler.getMemory().getScopedPackage().getCurrentPackage();
        while (true) {
            boolean isDeclared = registry.getFunctions(packageName).stream()
                    .anyMatch(fnDecl -> name.equals(fnDecl.getIdent().getSym()));
            if (isDeclared) {
                String className = registry.getDummyClassName(packageName);
                return packageName.isEmpty() ? className : packageName.replace('.', '/') + "/" + className;
            }
            if (packageName.isEmpty()) {
                return null;
            }
            packageName = packageName.substring(0, Math.max(0, packageName.lastIndexOf('.')));
        }
    }

    /**
     * Get the exception for a call without a matching method.
     *
     * @param compiler the compiler
     * @param ast      the call
     * @param name     the qualified name of the method
     * @param argTypes the types of the arguments
     * @return the exception
     */
    public static Swc4jByteCodeCompilerException getNotFoundException(
            ByteCodeCompiler compiler, ISwc4jAst ast, String name, List<String> argTypes) {
        return new Swc4jByteCodeCompilerException(compiler.getMemory().getScopedSourceCode().getSourceCode(), ast,
                "Method not found: " + name + " with argument types " + argTypes);
    }

    /**
     * Tell if there is a standalone function with a name.
     *
     * @param compiler the compiler
     * @param name     the name
     * @return true if a function with the name is visible
     */
    public static boolean hasFunction(ByteCodeCompiler compiler, String name) {
        return getFunctionOwner(compiler, name) != null;
    }

    /**
     * Infer the type of an argument for the selection of a method.
     *
     * @param compiler the compiler
     * @param argExpr  the argument
     * @return the descriptor, or a special type for a null and for a function literal
     * @throws Swc4jByteCodeCompilerException if a type is unknown
     */
    public static String inferArgumentType(ByteCodeCompiler compiler, ISwc4jAstExpr argExpr)
            throws Swc4jByteCodeCompilerException {
        ISwc4jAstExpr expr = AstUtils.stripParentheses(argExpr);
        if (expr instanceof Swc4jAstArrowExpr arrowExpr) {
            return MemberResolver.getFunctionType(arrowExpr.getParams().size());
        }
        if (expr instanceof Swc4jAstFnExpr fnExpr) {
            return MemberResolver.getFunctionType(fnExpr.getFunction().getParams().size());
        }
        String argType = compiler.getTypeResolver().inferTypeFromExpr(expr);
        return argType == null ? CodeBuilder.TYPE_NULL : argType;
    }

    /**
     * Infer the types of the arguments of a call.
     *
     * @param compiler    the compiler
     * @param args        the arguments
     * @param description the kind of the call for an error message
     * @return the types
     * @throws Swc4jByteCodeCompilerException if there is a spread argument
     */
    public static List<String> inferArgumentTypes(
            ByteCodeCompiler compiler, List<Swc4jAstExprOrSpread> args, String description)
            throws Swc4jByteCodeCompilerException {
        List<String> argTypes = new ArrayList<>();
        for (Swc4jAstExprOrSpread arg : args) {
            if (arg.getSpread().isPresent()) {
                throw new Swc4jByteCodeCompilerException(
                        compiler.getMemory().getScopedSourceCode().getSourceCode(), arg,
                        "Spread arguments not supported in " + description);
            }
            argTypes.add(inferArgumentType(compiler, arg.getExpr()));
        }
        return argTypes;
    }
}
